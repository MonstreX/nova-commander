//! Compare Panels and Compare With Clipboard (Integrity Checker's `RunComparePanels`,
//! `AskForCompareParams`, `RunCompareWithClipboard`): the active panel's selected files against the
//! same names under the passive panel's folder by CRC32, SHA1 or SHA-256 (the sizes first), told as
//! Validate tells; a file's sum against the clipboard's text, its sum told by its length (a menu when
//! two sums have it).

use std::path::Path;

use nc_plugin_sdk::{
    Closed, Dialog, DialogItem, Host, Menu, MenuItem, Message, Which, msg, shown_width,
};

use crate::algorithm::{Algorithm, could_be, same_sum};
use crate::files::{Target, targets};
use crate::generate::{folder_of, panel_folder};
use crate::progress::Progress;
use crate::run::{Runner, error_title, processing, tell};
use crate::settings::Settings;
use crate::validate::{Found, show_found};

/// The sums Compare Panels offers.
pub const SUMS: [Algorithm; 3] = [Algorithm::Crc32, Algorithm::Sha1, Algorithm::Sha256];

/// The dialog's items by index.
pub mod item {
    pub const SUM: usize = 1;
    pub const RECURSIVE: usize = 3;
    pub const RUN: usize = 5;
}

/// The "Compare" dialog with `algorithm` (the first of [`SUMS`] when it is none of them).
pub fn dialog(algorithm: Algorithm, recursive: bool) -> Dialog {
    let label = msg!(Algorithm, "Algorithm").text();
    let at = 5 + shown_width(label) + 1;
    let names: Vec<&str> = SUMS.iter().map(|one| one.name()).collect();
    let chosen = SUMS.iter().position(|one| *one == algorithm).unwrap_or(0);
    let recursive_text = msg!(Recursive, "Process directories &recursively").text();
    let items = vec![
        DialogItem::text(label).at(5, 2, at - 1, 2),
        DialogItem::list(&names, chosen).at(at, 2, at + 10, 2),
        DialogItem::separator().at(-1, 3, -1, 3),
        DialogItem::check(recursive_text, recursive).at(
            5,
            4,
            5 + shown_width(recursive_text) + 4,
            4,
        ),
        DialogItem::separator().at(-1, 5, -1, 5),
        DialogItem::button(msg!(Run, "Run").text())
            .default_button()
            .focus()
            .at(0, 6, 0, 6)
            .center_group(),
        DialogItem::button(msg!(Cancel, "Cancel").text())
            .at(0, 6, 0, 6)
            .center_group(),
    ];
    Dialog::new(msg!(Compare, "Compare").text(), items)
        .size(46, 9)
        .help("Compare")
        .fit_texts()
}

/// The sum and the depth the dialog closed by Run gives; none for Cancel or Esc.
pub fn from_dialog(closed: &Closed) -> Option<(Algorithm, bool)> {
    if closed.button != Some(item::RUN) {
        return None;
    }
    let chosen = closed.values.get(item::SUM).map_or(0, |value| value.state);
    let algorithm = (usize::try_from(chosen).ok()).and_then(|at| SUMS.get(at));
    let recursive = (closed.values.get(item::RECURSIVE)).is_some_and(|value| value.checked());
    Some((*algorithm.unwrap_or(&SUMS[0]), recursive))
}

/// Compare Panels.
pub fn compare_panels(host: &Host, settings: &mut Settings) {
    let items = host.selected_items(Which::Active);
    let (Some(active), Some(passive)) = (panel_folder(host), folder_of(host, Which::Passive))
    else {
        let text = msg!(
            FilePanelsOnly,
            "Only file panels are supported for comparison"
        )
        .text();
        tell(host, error_title(), &[text], true);
        return;
    };
    if items.is_empty() {
        return;
    }
    if active == passive {
        let text = msg!(NotItself, "Can not compare panel to itself").text();
        tell(host, error_title(), &[text], true);
        return;
    }
    let closed = host.dialog(&dialog(settings.compare_algorithm, true));
    let Some((algorithm, recursive)) = from_dialog(&closed) else {
        return;
    };
    let preparing = msg!(PreparingList, "Preparing file list").text();
    host.busy(processing(), &[preparing]);
    let Some(found) = targets(&items, recursive, &|| host.cancelled()) else {
        return;
    };
    if found.is_empty() {
        return;
    }
    if let Some(result) = compared(host, settings, algorithm, &found, &passive) {
        show_found(host, &result, &active);
    }
    if settings.remember_last {
        settings.compare_algorithm = algorithm;
        settings.save(host);
    }
}

/// How a file and its namesake compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pair {
    Same,
    Different,
    /// No namesake on the passive panel.
    Missing,
    /// A file could not be read and was skipped.
    Skipped,
    /// The run was stopped.
    Stopped,
}

/// The file `target` (the `index`th) against its namesake under `passive`: the sizes first, then the sums.
fn pair(
    runner: &mut Runner,
    target: &Target,
    index: usize,
    passive: &Path,
    algorithm: Algorithm,
) -> Pair {
    let other = passive.join(&target.shown);
    let other_size = (std::fs::metadata(&other).ok())
        .filter(std::fs::Metadata::is_file)
        .map(|metadata| metadata.len());
    let Some(other_size) = other_size else {
        runner.progress.skip(target.size * 2);
        return Pair::Missing;
    };
    if other_size != target.size {
        runner.progress.skip(target.size * 2);
        return Pair::Different;
    }
    let first = (target.path.as_path(), target.shown.as_str(), target.size);
    let second = (other.as_path(), target.shown.as_str(), other_size);
    let one = runner.sum(first, index * 2, algorithm, false);
    let two = (one.is_some()).then(|| runner.sum(second, index * 2 + 1, algorithm, false));
    match (one, two.flatten()) {
        (Some(one), Some(two)) if same_sum(&one, &two) => Pair::Same,
        (Some(_), Some(_)) => Pair::Different,
        _ if runner.aborted => Pair::Stopped,
        _ => Pair::Skipped,
    }
}

/// Each file against its namesake under `passive`; none when the run was stopped.
fn compared(
    host: &Host,
    settings: &Settings,
    algorithm: Algorithm,
    found: &[Target],
    passive: &Path,
) -> Option<Found> {
    let bytes: u64 = found.iter().map(|target| target.size).sum();
    let progress = Progress::new(algorithm.name(), found.len() * 2, bytes * 2);
    let mut runner = Runner::new(host, settings.confirm_abort, progress);
    let mut result = Found::default();
    for (index, target) in found.iter().enumerate() {
        let name = target.shown.clone();
        match pair(&mut runner, target, index, passive, algorithm) {
            Pair::Same => {}
            Pair::Different => result.mismatched.push(name),
            Pair::Missing => result.missing.push(name),
            Pair::Skipped => result.skipped += 1,
            Pair::Stopped => return None,
        }
    }
    Some(result)
}

/// The clipboard's text as a sum: its first word.
pub fn clipboard_sum(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or("")
}

/// Compare With Clipboard for `file`.
pub fn compare_clipboard(host: &Host, settings: &Settings, file: &Path) {
    let Some(text) = host.clipboard() else {
        let text = msg!(ClipboardError, "Can not get text from clipboard").text();
        tell(host, error_title(), &[text], true);
        return;
    };
    let wanted = clipboard_sum(&text).to_string();
    let Some(algorithm) = chosen_sum(host, &wanted) else {
        return;
    };
    let size = std::fs::metadata(file).map_or(0, |metadata| metadata.len());
    let shown = file.to_string_lossy();
    let progress = Progress::new(algorithm.name(), 1, size);
    let mut runner = Runner::new(host, settings.confirm_abort, progress);
    let Some(sum) = runner.sum((file, &shown, size), 0, algorithm, false) else {
        return;
    };
    let title = msg!(CalcComplete, "Calculation complete").text();
    if same_sum(&sum, &wanted) {
        let text = msg!(ClipboardMatch, "File hash matches the clipboard").text();
        tell(host, title, &[text], false);
        return;
    }
    let clipboard = format!("{} {wanted}", msg!(ClipboardHash, "Clipboard hash:").text());
    let own = format!("{} {sum}", msg!(FileHash, "File hash:").text());
    let text = msg!(ClipboardMismatch, "File hash does not match the clipboard").text();
    let message = Message::new(title, &[text, "\u{1}", &clipboard, &own])
        .warning()
        .left_align()
        .buttons(&[msg!(Ok, "OK").text()]);
    let _ = host.show(&message);
}

/// The sum `text` is: the one its length tells, or the one chosen in a menu when several have it;
/// none (told) when it is no sum, or the menu was left.
fn chosen_sum(host: &Host, text: &str) -> Option<Algorithm> {
    let fits = could_be(text);
    match fits.as_slice() {
        [] => {
            let text = msg!(NoHash, "Text in clipboard doesn't look like valid hash").text();
            tell(host, error_title(), &[text], true);
            None
        }
        [one] => Some(*one),
        several => {
            let items = (several.iter())
                .map(|one| MenuItem::new(one.name()))
                .collect();
            let title = msg!(SelectAlgorithm, "Select algorithm").text();
            let chosen = host.menu(&Menu::new(title, items))?.item?;
            several.get(chosen).copied()
        }
    }
}

#[cfg(test)]
#[path = "compare_tests.rs"]
mod tests;
