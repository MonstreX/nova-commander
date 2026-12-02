//! Generate Hashes (Integrity Checker's `RunGenerateHashes`, `AskForHashGenerationParams`): the dialog
//! (the sum, where its lists go - one list named there, beside each file, in each folder, the screen -,
//! folders at every depth, whole paths, the list's code page); an existing list asked about, one that
//! cannot be made said; the files summed under the progress window; the lists written or shown; the
//! selection cleared when the settings say so.

use std::path::{Path, PathBuf};

use nc_plugin_sdk::{
    Closed, Controls, Dialog, DialogEvent, DialogItem, Host, Message, Which, msg, shown_width,
};

use crate::algorithm::{ALL, Algorithm};
use crate::files::{Target, targets};
use crate::list::Entry;
use crate::output::{Lists, can_create, folders, separate, single, write_lists};
use crate::progress::Progress;
use crate::results::show_list;
use crate::run::{Runner, error_title, processing, tell};
use crate::settings::{ListPage, OUTPUTS, Output, PAGES, Settings};

/// What the dialog asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Params {
    pub algorithm: Algorithm,
    pub output: Output,
    /// The single list's name, relative to the panel's folder or whole.
    pub name: String,
    pub recursive: bool,
    pub absolute: bool,
    pub page: ListPage,
}

/// The dialog's items by index.
pub mod item {
    /// The first sum's radio button; the others follow in [`super::ALL`]'s order.
    pub const FIRST_SUM: usize = 1;
    pub const SINGLE: usize = 9;
    pub const SEPARATE: usize = 10;
    pub const FOLDERS: usize = 11;
    pub const DISPLAY: usize = 12;
    /// After the outputs' buttons (one group), placed under the first.
    pub const NAME: usize = 13;
    pub const RECURSIVE: usize = 15;
    pub const ABSOLUTE: usize = 16;
    pub const PAGE: usize = 18;
    pub const RUN: usize = 20;
}

/// The output's radio button.
fn output_item(output: Output) -> usize {
    match output {
        Output::Single => item::SINGLE,
        Output::Separate => item::SEPARATE,
        Output::Folders => item::FOLDERS,
        Output::Display => item::DISPLAY,
    }
}

impl Params {
    /// The first offer: the settings' sum and output; the list named after the one item, or else the
    /// panel's folder ("hashlist" without one), the sum's extension added when the settings say so.
    pub fn first(settings: &Settings, items: &[nc_plugin_sdk::PanelItem], folder: &Path) -> Self {
        let base = match items {
            [one] if !one.parent => one.name.clone(),
            _ => (folder.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| crate::output::FOLDER_LIST.to_string()),
        };
        let extension = match settings.auto_extension {
            true => settings.algorithm.extension(),
            false => "",
        };
        Self {
            algorithm: settings.algorithm,
            output: settings.output,
            name: format!("{base}{extension}"),
            recursive: true,
            absolute: false,
            page: settings.page,
        }
    }

    /// The dialog showing these.
    pub fn dialog(&self) -> Dialog {
        let line = |y: i32| DialogItem::separator().at(-1, y, -1, y);
        let label = |text: &str, y: i32| DialogItem::text(text).at(5, y, 5 + shown_width(text), y);
        let radio = |text: &str, on: bool, (x, y): (i32, i32)| {
            DialogItem::radio(text, on).at(x, y, x + shown_width(text) + 4, y)
        };
        let mut items = vec![label(msg!(Algorithm, "Algorithm").text(), 2)];
        for (at, one) in ALL.iter().enumerate() {
            let y = 3 + i32::try_from(at).unwrap_or(0);
            let text = format!("&{}. {}", at + 1, one.name());
            let button = radio(&text, *one == self.algorithm, (5, y));
            items.push(if at == 0 { button.group() } else { button });
        }
        items.push(line(9));
        items.push(label(msg!(OutputTo, "Output to").text(), 10));
        let outputs = [
            (Output::Single, msg!(ToFile, "Single &File").text(), 11),
            (
                Output::Separate,
                msg!(ToSeparate, "&Separate hash files").text(),
                13,
            ),
            (
                Output::Folders,
                msg!(ToFolders, "Directory hash files").text(),
                14,
            ),
            (Output::Display, msg!(ToScreen, "&Display").text(), 15),
        ];
        for (output, text, y) in outputs {
            let button = radio(text, output == self.output, (5, y));
            items.push(if output == Output::Single {
                button.group()
            } else {
                button
            });
        }
        // The list's name after the buttons, under the first (`AddEditField` moved up): an item between
        // them would part their group.
        let name = DialogItem::edit(&self.name).edit_path().focus();
        items.push(name.at(9, 12, 44, 12));
        items.extend(self.dialog_tail());
        let title = msg!(Generate, "Generate").text();
        Dialog::new(title, items)
            .size(50, 24)
            .help("Generate")
            .fit_texts()
    }

    /// The dialog's items after the outputs: the boxes, the code page, the buttons.
    fn dialog_tail(&self) -> Vec<DialogItem> {
        let check = |text: &str, on: bool, y: i32| {
            DialogItem::check(text, on).at(5, y, 5 + shown_width(text) + 4, y)
        };
        let page_label = msg!(FileEncoding, "File Encoding").text();
        let page_at = 5 + shown_width(page_label) + 1;
        let pages: Vec<&str> = PAGES.iter().map(|one| one.name()).collect();
        let page = PAGES.iter().position(|one| *one == self.page).unwrap_or(0);
        let recursive = msg!(Recursive, "Process directories &recursively").text();
        vec![
            DialogItem::separator().at(-1, 16, -1, 16),
            check(recursive, self.recursive, 17),
            check(
                msg!(Absolute, "Store &absolute paths").text(),
                self.absolute,
                18,
            ),
            DialogItem::text(page_label).at(5, 19, page_at - 1, 19),
            DialogItem::list(&pages, page).at(page_at, 19, page_at + 8, 19),
            DialogItem::separator().at(-1, 20, -1, 20),
            DialogItem::button(msg!(Run, "Run").text())
                .default_button()
                .at(0, 21, 0, 21)
                .center_group(),
            DialogItem::button(msg!(Cancel, "Cancel").text())
                .at(0, 21, 0, 21)
                .center_group(),
        ]
    }

    /// What the dialog closed by Run gives; none for Cancel or Esc.
    pub fn from_dialog(closed: &Closed) -> Option<Self> {
        if closed.button != Some(item::RUN) {
            return None;
        }
        let on = |at: usize| closed.values.get(at).is_some_and(|value| value.checked());
        let algorithm = (0..ALL.len())
            .find(|at| on(item::FIRST_SUM + at))
            .map_or(Algorithm::Md5, |at| ALL[at]);
        let output = (OUTPUTS.into_iter())
            .find(|one| on(output_item(*one)))
            .unwrap_or(Output::Single);
        let page = closed.values.get(item::PAGE).map_or(0, |value| value.state);
        let page = usize::try_from(page).ok().and_then(|at| PAGES.get(at));
        Some(Self {
            algorithm,
            output,
            name: closed
                .values
                .get(item::NAME)
                .map(|value| value.text.trim().to_string())
                .unwrap_or_default(),
            recursive: on(item::RECURSIVE),
            absolute: on(item::ABSOLUTE),
            page: page.copied().unwrap_or(ListPage::Utf8),
        })
    }
}

/// `name`'s extension changed to `algorithm`'s when it is another sum's own (`HashParamsDlgProc`: a
/// name of the user's own stays).
pub fn renamed(name: &str, algorithm: Algorithm) -> Option<String> {
    let dot = name.rfind('.')?;
    let extension = &name[dot..];
    let other = (ALL.iter()).any(|one| *one != algorithm && one.extension() == extension);
    other.then(|| format!("{}{}", &name[..dot], algorithm.extension()))
}

/// The dialog's handler: a sum chosen renames the list when the settings add extensions.
fn handle(event: &DialogEvent, controls: &mut Controls, auto_extension: bool) -> bool {
    let DialogEvent::Changed(at) = *event else {
        return true;
    };
    let sums = item::FIRST_SUM..item::FIRST_SUM + ALL.len();
    if auto_extension && sums.contains(&at) && controls.value(at).checked() {
        let name = controls.value(item::NAME).text;
        if let Some(new) = renamed(&name, ALL[at - item::FIRST_SUM]) {
            controls.set_text(item::NAME, &new);
        }
    }
    true
}

/// The panel's folder the names are relative to: a disk's, or a plugin's whose items are files.
pub fn panel_folder(host: &Host) -> Option<PathBuf> {
    folder_of(host, Which::Active)
}

/// The folder of the panel `which` when it is a panel of files (Integrity Checker's `IsReadablePanel`).
pub fn folder_of(host: &Host, which: Which) -> Option<PathBuf> {
    let panel = host.panel(which)?;
    let readable = panel.kind == nc_plugin_sdk::PanelKind::Files
        && (panel.plugin.is_none() || panel.real_names);
    let folder = match panel.plugin {
        None => panel.folder,
        Some(_) => panel.disk_folder,
    };
    readable.then(|| PathBuf::from(folder))
}

/// Generate Hashes on the active panel.
pub fn generate(host: &Host, settings: &mut Settings) {
    let Some(folder) = panel_folder(host) else {
        return;
    };
    let items = host.selected_items(Which::Active);
    if items.is_empty() {
        let text = msg!(NoFilesSelected, "No files selected").text();
        tell(host, error_title(), &[text], true);
        return;
    }
    let Some((params, list)) = ask(host, settings, &items, &folder) else {
        return;
    };
    let preparing = msg!(PreparingList, "Preparing file list").text();
    host.busy(processing(), &[preparing]);
    let Some(found) = targets(&items, params.recursive, &|| host.cancelled()) else {
        return;
    };
    let Some(entries) = summed(host, settings, &params, &found) else {
        return;
    };
    if put(host, &params, &folder, list.as_deref(), &entries) && settings.clear_selection {
        let _ = host.select_all(Which::Active, false);
    }
    if settings.remember_last {
        settings.algorithm = params.algorithm;
        settings.save(host);
    }
    let _ = host.reread(Which::Active, true);
}

/// The dialog until its answer may be done: a single list's place there, asked about when it exists,
/// told when it cannot be made (the dialog again then).
fn ask(
    host: &Host,
    settings: &Settings,
    items: &[nc_plugin_sdk::PanelItem],
    folder: &Path,
) -> Option<(Params, Option<PathBuf>)> {
    let mut params = Params::first(settings, items, folder);
    let auto = settings.auto_extension;
    loop {
        // The dialog opens with what was answered before.
        let dialog = params.dialog();
        let closed = host.dialog_with(&dialog, |event, controls| handle(&event, controls, auto));
        params = Params::from_dialog(&closed)?;
        if params.output != Output::Single {
            return Some((params, None));
        }
        let path = folder.join(&params.name);
        // A file there is asked about (`IsFile`); a folder or no name cannot be made, as one elsewhere.
        if path.is_file() {
            if overwrite(host, &params.name) {
                return Some((params, Some(path)));
            }
        } else if can_create(&path) {
            return Some((params, Some(path)));
        } else {
            let text = msg!(CannotSave, "Can not save hashlist to file").text();
            tell(host, error_title(), &[text, &params.name], true);
        }
    }
}

/// "File ... already exists. Overwrite?": true for Yes.
fn overwrite(host: &Host, name: &str) -> bool {
    let text = msg!(OverwriteText, "File {0} already exists. Overwrite?").fill(&[&name]);
    let message = Message::new(msg!(OverwriteTitle, "Overwrite file").text(), &[&text])
        .warning()
        .buttons(&[msg!(Yes, "Yes").text(), msg!(No, "No").text()]);
    host.show(&message) == Some(0)
}

/// The files' sums, each named as the list names it; none when the run was stopped.
fn summed(
    host: &Host,
    settings: &Settings,
    params: &Params,
    found: &[Target],
) -> Option<Vec<Entry>> {
    let total = found.iter().map(|target| target.size).sum();
    let progress = Progress::new(params.algorithm.name(), found.len(), total);
    let mut runner = Runner::new(host, settings.confirm_abort, progress);
    let mut entries = Vec::new();
    for (index, target) in found.iter().enumerate() {
        let file = (target.path.as_path(), target.shown.as_str(), target.size);
        match runner.sum(file, index, params.algorithm, settings.uppercase) {
            Some(sum) => entries.push(Entry {
                name: match params.absolute {
                    true => target.path.to_string_lossy().into_owned(),
                    false => target.shown.clone(),
                },
                sum,
                algorithm: params.algorithm,
            }),
            None if runner.aborted => return None,
            None => {}
        }
    }
    Some(entries)
}

/// The sums where the dialog said: whether all went.
fn put(
    host: &Host,
    params: &Params,
    folder: &Path,
    list: Option<&Path>,
    entries: &[Entry],
) -> bool {
    let lists: Lists = match (params.output, list) {
        (Output::Display, _) => {
            show_list(host, entries);
            return true;
        }
        (Output::Single, Some(list)) => single(list, entries),
        (Output::Separate, _) => separate(folder, entries),
        (Output::Folders, _) => folders(folder, entries),
        (Output::Single, None) => return false,
    };
    let encode = |text: &str| encoded(host, params.page, text);
    let (_, failed) = write_lists(&lists, &encode);
    if let Some(first) = failed.first() {
        let text = msg!(CannotSave, "Can not save hashlist to file").text();
        tell(
            host,
            error_title(),
            &[text, &first.display().to_string()],
            true,
        );
    }
    failed.is_empty()
}

/// A list's text in its code page (UTF-8 as it is); none when the host cannot make it (a page the
/// system has not, a text over the host's most).
pub fn encoded(host: &Host, page: ListPage, text: &str) -> Option<Vec<u8>> {
    match page.host_page() {
        Some(page) => host.encode(page, text),
        None => Some(text.as_bytes().to_vec()),
    }
}

#[cfg(test)]
#[path = "generate_tests.rs"]
mod tests;
