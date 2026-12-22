//! A disk's folder that cannot be entered (the owner's friend, 2026-12-22: a junction to a place that is
//! gone said only "The system cannot find the path specified"). FAR's `TryParentFolder` on Windows:
//! "Error", the folder, "Jump to the nearest existing folder?", the system's text, Yes / No; far2l's
//! `SetDirectory` on Linux: the folder, the system's text, Ignore / Retry, and "Get out" when the folder
//! above failed. Both say first what is wrong with the path (ours, the owner: "какой именно путь - и что
//! не так"): the part of it that is gone, or the link that leads where nothing is.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use super::App;
use super::command::Side;
use super::dialog::{Dialog, FormAction};
use super::form::{Control, Form, Item};
use super::plugins::message::wrapped;
use super::waiting::Then;
use crate::lang::msg;
use crate::platform;
use crate::vfs::VfsPath;

/// The dialog's width and the width of its lines.
const WIDTH: u16 = 66;
const TEXT_WIDTH: usize = 56;

/// The error of a disk's folder entered, with the folder (the message names it). Its text is the
/// system's, so whatever else shows the error shows what it did.
#[derive(Debug)]
pub(in crate::app) struct CannotEnter {
    folder: PathBuf,
    error: io::Error,
}

impl fmt::Display for CannotEnter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(formatter)
    }
}

impl std::error::Error for CannotEnter {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

/// `error` of entering `dir`, with the folder when it is a disk's (a plugin's keeps its own message); a
/// reading stopped by Esc stays as it is.
pub(in crate::app) fn cannot_enter(dir: &VfsPath, error: io::Error) -> io::Error {
    match dir.as_local() {
        Some(folder) if error.kind() != io::ErrorKind::Interrupted => io::Error::new(
            error.kind(),
            CannotEnter {
                folder: folder.to_path_buf(),
                error,
            },
        ),
        _ => error,
    }
}

/// What is wrong with a folder that could not be entered, as the disk tells it now.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::app) enum Wrong {
    /// This part of the path is not there (the first part that is not).
    Gone(PathBuf),
    /// The link on the way leads to a place that is not there.
    BrokenLink { link: PathBuf, target: PathBuf },
    /// The folder is a link (its own rights refuse it, or its place does): where it leads.
    Link(PathBuf),
    /// Nothing to add to the system's text.
    Nothing,
}

/// The deepest part of `folder` there is decides: a link whose place is gone, the part under it that is
/// not there, or the folder itself as a link (one whose place refuses to be opened, as Windows' profile
/// links "Start Menu" and the like do, leads somewhere that is there). A part the disk refuses to tell
/// of adds nothing.
pub(in crate::app) fn what_is_wrong(folder: &Path) -> Wrong {
    let mut missing = None;
    for part in folder.ancestors() {
        match std::fs::symlink_metadata(part) {
            Ok(found) => {
                let link = found.file_type().is_symlink();
                let gone = |error: io::Error| error.kind() == io::ErrorKind::NotFound;
                if link && std::fs::metadata(part).is_err_and(gone) {
                    return Wrong::BrokenLink {
                        link: part.to_path_buf(),
                        target: target_of(part).unwrap_or_default(),
                    };
                }
                return match missing {
                    Some(missing) => Wrong::Gone(missing),
                    // A link that does not even tell where it leads (its rights refuse that too).
                    None if link => target_of(part).map_or(Wrong::Nothing, Wrong::Link),
                    None => Wrong::Nothing,
                };
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                missing = Some(part.to_path_buf());
            }
            Err(_) => return Wrong::Nothing,
        }
    }
    Wrong::Nothing
}

/// Where a link leads, a relative target taken from the link's folder; none when it cannot be read.
fn target_of(link: &Path) -> Option<PathBuf> {
    let target = platform::files::link_target(link).ok()?;
    match link.parent() {
        Some(up) if target.is_relative() => Some(up.join(target)),
        _ => Some(target),
    }
}

/// FAR's `CutToExistingParent`: the nearest folder above `folder` that is there, and the name under it
/// on the way (the cursor goes on it).
pub(in crate::app) fn nearest_folder(folder: &Path) -> Option<(PathBuf, Option<String>)> {
    let nearest = folder.ancestors().skip(1).find(|up| up.is_dir())?;
    let name = (folder.strip_prefix(nearest).ok())
        .and_then(|rest| rest.components().next())
        .map(|part| part.as_os_str().to_string_lossy().into_owned());
    Some((nearest.to_path_buf(), name))
}

/// The lines saying what is wrong.
fn wrong_lines(folder: &Path, wrong: &Wrong) -> Vec<String> {
    let (said, path) = match wrong {
        Wrong::Gone(missing) => (
            msg!(EnterPathGone, "This path no longer exists:"),
            missing.display().to_string(),
        ),
        Wrong::BrokenLink { link, target } if link == folder || target.as_os_str().is_empty() => (
            msg!(
                EnterLinkBroken,
                "The link leads to a folder that does not exist:"
            ),
            match target.as_os_str().is_empty() {
                true => link.display().to_string(),
                false => target.display().to_string(),
            },
        ),
        Wrong::BrokenLink { link, target } => (
            msg!(
                EnterLinkBroken,
                "The link leads to a folder that does not exist:"
            ),
            format!("{} → {}", link.display(), target.display()),
        ),
        Wrong::Link(target) => (
            msg!(EnterLinkTo, "The link leads to:"),
            target.display().to_string(),
        ),
        Wrong::Nothing => return Vec::new(),
    };
    let mut lines = wrapped(said.text(), TEXT_WIDTH);
    lines.extend(wrapped(&path, TEXT_WIDTH));
    lines
}

/// What the dialog's buttons do, found off the screen's thread with its lines.
struct Found {
    lines: Vec<String>,
    nearest: Option<(PathBuf, Option<String>)>,
    up_failed: bool,
}

impl App {
    /// `error` from entering a folder on the panel of `side`: the dialog of FAR or far2l when it names a
    /// disk's folder, else the message under `title` as before.
    pub(in crate::app) fn show_enter_error(&mut self, side: Side, title: &str, error: &io::Error) {
        let Some(failure) = (error.get_ref()).and_then(|inner| inner.downcast_ref::<CannotEnter>())
        else {
            return self.show_dialog(Dialog::error(title, vec![error.to_string()]));
        };
        let folder = failure.folder.clone();
        let system = failure.error.to_string();
        // far2l's "Get out": the folder above the panel's failed.
        let up_failed = (self.panels[side.index()].path.parent())
            .and_then(|up| up.as_local().map(Path::to_path_buf))
            .is_some_and(|up| up == folder);
        self.wait_for(Vec::new(), move || -> Then {
            let wrong = what_is_wrong(&folder);
            let found = Found {
                lines: wrong_lines(&folder, &wrong),
                nearest: nearest_folder(&folder),
                up_failed,
            };
            Box::new(move |app: &mut App| app.ask_about_folder(side, folder, &system, found))
        });
    }

    fn ask_about_folder(&mut self, side: Side, folder: PathBuf, system: &str, found: Found) {
        let mut lines = wrapped(&folder.display().to_string(), TEXT_WIDTH);
        lines.extend(found.lines);
        let near = platform::files::NEAREST_FOLDER_QUESTION;
        if near {
            lines.push(msg!(NeedNearPath, "Jump to the nearest existing folder?").to_string());
        }
        let mut items: Vec<Item> = Vec::new();
        let mut y = 2;
        for line in lines {
            items.push(Item::new(5, y, Control::Text(line)));
            y += 1;
        }
        items.push(Item::new(0, y, Control::Separator));
        y += 1;
        for line in wrapped(system, TEXT_WIDTH) {
            items.push(Item::new(5, y, Control::Text(line)));
            y += 1;
        }
        items.push(Item::new(0, y, Control::Separator));
        let buttons = match (near, found.up_failed) {
            (true, _) => vec![msg!(HYes, "&Yes").text(), msg!(HNo, "&No").text()],
            (false, false) => vec![msg!(Ignore, "Ignore").text(), msg!(HRetry, "&Retry").text()],
            (false, true) => vec![
                msg!(Ignore, "Ignore").text(),
                msg!(HRetry, "&Retry").text(),
                msg!(GetOut, "&Get out").text(),
            ],
        };
        let first = items.len();
        for (at, label) in buttons.into_iter().enumerate() {
            let button = Control::Button {
                label: label.to_string(),
                default: at == 0,
            };
            items.push(Item::new(0, y + 1, button));
        }
        let form = Form::new(msg!(Error, "Error").text(), WIDTH, y + 3, items).warning();
        self.show_dialog(Dialog::Form {
            form,
            action: FormAction::EnterFailed {
                side,
                folder,
                nearest: found.nearest,
                first,
            },
        });
    }

    /// FAR's Yes: the nearest folder there is; far2l's Retry: the folder again, "Get out": the nearest.
    pub(in crate::app) fn finish_enter_failed(
        &mut self,
        button: Option<usize>,
        (side, folder, nearest, first): EnterFailed,
    ) {
        let Some(pressed) = button.and_then(|at| at.checked_sub(first)) else {
            return;
        };
        let near = platform::files::NEAREST_FOLDER_QUESTION;
        let (target, focus) = match (near, pressed) {
            (true, 0) | (false, 2) => match nearest {
                Some((up, name)) => (up, name),
                None => return,
            },
            (false, 1) => (folder, None),
            _ => return,
        };
        let panel = &mut self.panels[side.index()];
        if let Err(error) = panel.change_dir(&VfsPath::local(&target), focus.as_deref()) {
            let title = msg!(DriveChangeDirectory, "Change directory").to_string();
            self.show_enter_error(side, &title, &error);
        }
    }
}

/// The dialog's action: the panel's side, the folder, the nearest one above it with the name to put
/// the cursor on, the form's first button.
pub(in crate::app) type EnterFailed = (Side, PathBuf, Option<(PathBuf, Option<String>)>, usize);

#[cfg(test)]
#[path = "enter_failure_tests.rs"]
mod tests;
