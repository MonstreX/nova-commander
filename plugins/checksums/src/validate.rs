//! Validate Files (Integrity Checker's `RunValidateFiles`, `AskValidationFileParams`,
//! `DisplayValidationResults`): a hash list read in its code page, its files found (a relative name under
//! the list's own folder), the missing ones told unless ignored, the others summed under the progress
//! window, each against its sum, stopping at the first that differs when asked; "No mismatches found"
//! or the lists of the mismatched and the missing files with "To Clipboard", the mismatched ones of the
//! panel's folder then selected.

use std::path::{Path, PathBuf};

use nc_plugin_sdk::{Closed, Dialog, DialogItem, Host, Which, msg, shown_width};

use crate::algorithm::same_sum;
use crate::list::{Entry, read};
use crate::progress::Progress;
use crate::results::show_lines;
use crate::run::{Runner, error_title, processing, tell};
use crate::settings::{ListPage, PAGES, Settings};

/// What the parameters' dialog asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub page: ListPage,
    pub ignore_missing: bool,
    pub stop_on_first: bool,
}

/// The parameters' dialog's items by index.
pub mod item {
    pub const PAGE: usize = 1;
    pub const IGNORE_MISSING: usize = 2;
    pub const STOP_ON_FIRST: usize = 3;
    pub const RUN: usize = 5;
}

impl Options {
    pub fn of(settings: &Settings) -> Self {
        Self {
            page: settings.page,
            ignore_missing: false,
            stop_on_first: false,
        }
    }

    /// "Validate Options" (`AskValidationFileParams`).
    pub fn dialog(&self) -> Dialog {
        let label = msg!(FileEncoding, "File Encoding").text();
        let page_at = 5 + shown_width(label) + 1;
        let pages: Vec<&str> = PAGES.iter().map(|one| one.name()).collect();
        let page = PAGES.iter().position(|one| *one == self.page).unwrap_or(0);
        let check = |text: &str, on: bool, y: i32| {
            DialogItem::check(text, on).at(5, y, 5 + shown_width(text) + 4, y)
        };
        let items = vec![
            DialogItem::text(label).at(5, 2, page_at - 1, 2),
            DialogItem::list(&pages, page).at(page_at, 2, page_at + 8, 2),
            check(
                msg!(IgnoreMissing, "&Ignore missing files").text(),
                self.ignore_missing,
                3,
            ),
            check(
                msg!(StopOnFirst, "&Stop on first mismatch").text(),
                self.stop_on_first,
                4,
            ),
            DialogItem::separator().at(-1, 5, -1, 5),
            DialogItem::button(msg!(Run, "Run").text())
                .default_button()
                .at(0, 6, 0, 6)
                .center_group(),
            DialogItem::button(msg!(Cancel, "Cancel").text())
                .at(0, 6, 0, 6)
                .center_group(),
        ];
        let title = msg!(ValidateOptions, "Validate Options").text();
        Dialog::new(title, items)
            .size(46, 9)
            .help("Validate")
            .fit_texts()
    }

    /// What the dialog closed by Run gives; none for Cancel or Esc.
    pub fn from_dialog(closed: &Closed) -> Option<Self> {
        if closed.button != Some(item::RUN) {
            return None;
        }
        let on = |at: usize| closed.values.get(at).is_some_and(|value| value.checked());
        let page = closed.values.get(item::PAGE).map_or(0, |value| value.state);
        let page = usize::try_from(page).ok().and_then(|at| PAGES.get(at));
        Some(Self {
            page: page.copied().unwrap_or(ListPage::Utf8),
            ignore_missing: on(item::IGNORE_MISSING),
            stop_on_first: on(item::STOP_ON_FIRST),
        })
    }
}

/// A list's file: its name made the system's path, under `folder` when it is relative.
pub fn place_of(folder: &Path, name: &str) -> PathBuf {
    if Path::new(name).is_absolute() || name.starts_with(r"\\") {
        return PathBuf::from(name);
    }
    (name.split(['\\', '/']))
        .filter(|part| !part.is_empty() && *part != ".")
        .fold(folder.to_path_buf(), |path, part| path.join(part))
}

/// What a validation found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub mismatched: Vec<String>,
    pub missing: Vec<String>,
    pub skipped: usize,
}

/// The lines of the results' window (`DisplayValidationResults`).
pub fn result_lines(found: &Found) -> Vec<String> {
    let mut lines = Vec::new();
    let mut part = |title: String, names: &[String]| {
        if !names.is_empty() {
            lines.push(title);
            lines.extend(names.iter().map(|name| format!("  {name}")));
        }
    };
    let count = found.mismatched.len();
    part(
        msg!(Mismatched, "Mismatched Files ({0})").fill(&[&count]),
        &found.mismatched,
    );
    let count = found.missing.len();
    part(
        msg!(Missing, "Missing Files ({0})").fill(&[&count]),
        &found.missing,
    );
    lines
}

/// The text of a list's bytes in `page`.
fn text_of(host: &Host, page: ListPage, bytes: &[u8]) -> String {
    match page.host_page() {
        Some(page) => (host.decode(page, bytes))
            .unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned()),
        None => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// The entries of the list at `path`; none when it is no list or holds none.
fn entries_of(host: &Host, path: &Path, page: ListPage) -> Option<Vec<Entry>> {
    let bytes = std::fs::read(path).ok()?;
    let extension = (path.extension())
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    read(&text_of(host, page, &bytes), &extension).filter(|entries| !entries.is_empty())
}

/// Validate the list at `path`: `ask` shows the parameters first; `silent` tells nothing of a list
/// that is none (the prefix's caller does). Whether it was a list.
pub fn validate(host: &Host, settings: &Settings, path: &Path, ask: bool, silent: bool) -> bool {
    let mut options = Options::of(settings);
    if !silent && ask {
        let closed = host.dialog(&options.dialog());
        match Options::from_dialog(&closed) {
            Some(chosen) => options = chosen,
            None => return false,
        }
    }
    let Some(entries) = entries_of(host, path, options.page) else {
        if !silent {
            let text = msg!(NotList, "File is not a valid hash list").text();
            tell(host, error_title(), &[text], true);
        }
        return false;
    };
    let folder = path.parent().unwrap_or(Path::new("")).to_path_buf();
    let preparing = msg!(PreparingList, "Preparing file list").text();
    host.busy(processing(), &[preparing]);
    let mut found = Found::default();
    let mut present = Vec::new();
    for entry in &entries {
        let place = place_of(&folder, &entry.name);
        match std::fs::metadata(&place) {
            Ok(metadata) if metadata.is_file() => present.push((entry, place, metadata.len())),
            _ if options.ignore_missing => {}
            _ => found.missing.push(entry.name.clone()),
        }
    }
    if present.is_empty() {
        let title = msg!(NoFilesTitle, "No files").text();
        let text = msg!(NoFilesText, "No files from hash list exists").text();
        tell(host, title, &[text], true);
        return true;
    }
    if check(host, settings, &present, &options, &mut found) {
        show_found(host, &found, &folder);
    }
    true
}

/// The present files summed against their entries; false when the run was stopped.
fn check(
    host: &Host,
    settings: &Settings,
    present: &[(&Entry, PathBuf, u64)],
    options: &Options,
    found: &mut Found,
) -> bool {
    let total = present.iter().map(|(.., size)| size).sum();
    let first = present[0].0.algorithm.name();
    let mut runner = Runner::new(
        host,
        settings.confirm_abort,
        Progress::new(first, present.len(), total),
    );
    for (index, (entry, place, size)) in present.iter().enumerate() {
        match runner.sum((place, &entry.name, *size), index, entry.algorithm, false) {
            Some(sum) if same_sum(&sum, &entry.sum) => {}
            Some(_) => {
                found.mismatched.push(entry.name.clone());
                if options.stop_on_first {
                    break;
                }
            }
            None if runner.aborted => return false,
            None => found.skipped += 1,
        }
    }
    true
}

/// The results: "No mismatches found" (with the files skipped), or their lists; the mismatched files
/// of the active panel's folder selected when the list is in it.
pub fn show_found(host: &Host, found: &Found, folder: &Path) {
    let title = msg!(ValidationComplete, "Complete").text();
    if found.mismatched.is_empty() && found.missing.is_empty() {
        let good = msg!(NoMismatches, "No mismatches found").text();
        let text = match found.skipped {
            0 => good.to_string(),
            count => {
                let skipped = msg!(Skipped, "file(s) were skipped").text();
                format!("{good} ({count} {skipped})")
            }
        };
        tell(host, title, &[&text], false);
        return;
    }
    show_lines(host, title, &result_lines(found));
    let panel = crate::generate::panel_folder(host);
    if panel.as_deref() == Some(folder) {
        let here: Vec<String> = (found.mismatched.iter())
            .filter(|name| !name.contains(['\\', '/']))
            .cloned()
            .collect();
        let _ = host.select(Which::Active, &here, true);
    }
}

#[cfg(test)]
#[path = "validate_tests.rs"]
mod tests;
