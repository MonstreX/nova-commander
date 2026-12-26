//! F7's folder that could not be made, as FAR's `retryable_ui_operation` asks (`mkdir.cpp`: "Cannot create
//! the folder", the name, why; Retry / Skip / Skip all / Cancel). Skip goes on with the names after it,
//! Skip all passes by every one that fails (U18i).

use std::path::{Path, PathBuf};

use super::App;
use super::dialog::{ConfirmAction, Dialog};
use crate::lang::msg;
use crate::platform::files::{AsText as _, NewLink};

/// The names F7 was making and the one that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub parent: PathBuf,
    pub names: Vec<String>,
    pub at: usize,
    pub link: Option<(NewLink, String)>,
    /// Why, in words (looked at on the worker).
    pub reason: String,
    /// The folders were there and the link was what failed (FAR's `add_reparse_point`).
    pub link_failed: bool,
}

const RETRY: usize = 0;
const SKIP: usize = 1;
const SKIP_ALL: usize = 2;

/// Why `name` could not be made in `parent`: what stands in its place said plainly (the system's text
/// names the path in its own spelling), else the system's text.
pub(super) fn reason(parent: &Path, name: &str, error: &std::io::Error) -> String {
    if error.kind() != std::io::ErrorKind::AlreadyExists {
        return error.to_string();
    }
    if parent.join(name.trim()).is_dir() {
        msg!(JobFolderExists, "a folder with this name exists").to_string()
    } else {
        msg!(JobFileExists, "a file with this name exists").to_string()
    }
}

impl App {
    pub(super) fn make_dir_failed(&mut self, failure: Failure) {
        self.reread_panels();
        let name = failure.parent.join(failure.names[failure.at].trim());
        let what = match failure.link_failed {
            true => msg!(CopyCannotCreateLink, "Cannot create the link"),
            false => msg!(CannotCreateFolder, "Cannot create the folder"),
        };
        self.show_dialog(Dialog::Confirm {
            title: msg!(Error, "Error").to_string(),
            lines: vec![
                what.to_string(),
                name.text().into_owned(),
                failure.reason.clone(),
            ],
            buttons: vec![
                msg!(DeleteRetry, "&Retry").text(),
                msg!(DeleteFileSkip, "&Skip").text(),
                msg!(DeleteFileSkipAll, "S&kip all").text(),
                msg!(Cancel, "Cancel").text(),
            ],
            focused: 0,
            danger: true,
            action: ConfirmAction::MakeDirFailed(Box::new(failure)),
        });
    }

    pub(super) fn answer_make_dir_failed(&mut self, failure: Failure, button: usize) {
        let Failure {
            parent,
            names,
            at,
            link,
            ..
        } = failure;
        let (from, skip_errors) = match button {
            RETRY => (at, false),
            SKIP => (at + 1, false),
            SKIP_ALL => (at + 1, true),
            _ => return,
        };
        let rest = names[from..].to_vec();
        if rest.is_empty() {
            // The last name skipped: the cursor on it as FAR's `GoToFile(LastCreatedPath)`, where
            // something of that name stands.
            let tried = parent.join(names[at].trim());
            return self.made_dir(&parent, Ok(tried));
        }
        self.make_dirs_skipping(rest, link, Some(parent), skip_errors);
    }
}
