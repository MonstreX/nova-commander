//! The copy dialog with a server's side (ADR-0037): a panel the program copies
//! (`PanelLook::program_copies`) as the source or the target. The row of "Access rights" (a disk's
//! ACLs: nothing on a server, nothing a server's file gives a disk) holds its plugin's transfer
//! settings instead - a button that opens the plugin's dialog of them and its line of them.

use super::super::dialog::{Dialog, FormAction};
use super::super::form::{Control, Form, Place, shown_width};
use super::{SECURITY_COPY, SECURITY_INHERIT, WIDTH};
use crate::lang::msg;
use crate::vfs::VfsPath;
use crate::vfs::transfer_settings::TransferSettings;

/// "Transfer settings...", where "Access rights:" is.
pub const SETTINGS_BUTTON: usize = super::SECURITY_DEFAULT - 1;
/// The plugin's line of the settings, where "Default" is.
pub const SETTINGS_SUMMARY: usize = super::SECURITY_DEFAULT;

/// The server's side of a copy: its panel's folder (whose plugin keeps the settings), whether the copy
/// goes into it, and the settings the copy takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSide {
    pub path: VfsPath,
    pub upload: bool,
    pub settings: TransferSettings,
}

/// A copy dialog with a server's side given its plugin's settings: kept for the copy, their line shown.
pub fn settle_dialog(dialog: &mut Dialog, settings: TransferSettings) {
    if let Dialog::Form {
        form,
        action: FormAction::Transfer {
            remote: Some(side), ..
        },
    } = dialog
    {
        show_settings(form, &settings);
        side.settings = settings;
    }
}

/// The rows a line too long for the button's row takes under it at most (NetBox shows it on rows of its
/// own); the last one cut.
const MOST_ROWS: usize = 4;

/// The row of "Access rights" turned into the transfer settings' button and line: beside the button
/// when it fits, else on rows of its own under it, the dialog that much taller (the owner: a row more
/// rather than a line cut). Shown again (the plugin's answer), the rows added before go first.
pub(super) fn show_settings(form: &mut Form, settings: &TransferSettings) {
    let label = msg!(CopyTransferSettings, "Transfer &settings...").to_string();
    ungrow(form);
    // The button's brackets and spaces around its label: `[ label ]`.
    let beside_x = 5 + shown_width(&label) + 4 + 1;
    let beside = WIDTH.saturating_sub(beside_x + 5);
    // The plugin's text as it is: its `&` shown, not a hotkey (the second review).
    let fits = crate::app::text_cut::cells(&settings.summary) <= usize::from(beside);
    let (summary, summary_x) = match fits {
        true => (shown_as_is(&settings.summary), beside_x),
        false => (grow(form, &settings.summary), 5),
    };
    if let Some(button) = form.items.get_mut(SETTINGS_BUTTON) {
        button.control = Control::Button {
            label,
            default: false,
        };
        button.place = Place::At;
        button.x = 5;
    }
    if let Some(line) = form.items.get_mut(SETTINGS_SUMMARY) {
        line.control = Control::Text(summary);
        line.x = summary_x;
    }
    for index in [SECURITY_COPY, SECURITY_INHERIT] {
        if let Some(item) = form.items.get_mut(index) {
            (item.hidden, item.disabled) = (true, true);
        }
    }
}

/// The row of the settings' button.
fn button_row(form: &Form) -> u16 {
    form.items.get(SETTINGS_BUTTON).map_or(5, |button| button.y)
}

/// `summary` on rows of their own under the button: every item below moved down, the dialog taller; the
/// first row (for the summary's item) given back, the others added as items after the rest.
fn grow(form: &mut Form, summary: &str) -> String {
    let room = usize::from(WIDTH - 10);
    let mut rows = crate::app::plugins::message::wrapped(summary, room);
    if rows.len() > MOST_ROWS {
        let rest = rows.split_off(MOST_ROWS - 1).join(" ");
        rows.push(crate::app::text_cut::truncate_right(&rest, room));
    }
    let rows: Vec<String> = rows.iter().map(|line| shown_as_is(line)).collect();
    let added = u16::try_from(rows.len()).unwrap_or(1);
    let row = button_row(form);
    for (index, item) in form.items.iter_mut().enumerate() {
        if item.y > row && index != SETTINGS_SUMMARY {
            item.y += added;
        }
    }
    form.height += added;
    let mut rows = rows.into_iter();
    let first = rows.next().unwrap_or_default();
    for (below, line) in (2..).zip(rows) {
        form.items.push(super::super::form::Item::new(
            5,
            row + below,
            Control::Text(line),
        ));
    }
    if let Some(summary) = form.items.get_mut(SETTINGS_SUMMARY) {
        summary.y = row + 1;
    }
    first
}

/// A text item showing `text` as it is: its `&` doubled, so none marks a hotkey.
fn shown_as_is(text: &str) -> String {
    text.replace('&', "&&")
}

/// The rows [`grow`] added taken away: its items after the rest dropped, the items below moved back up.
fn ungrow(form: &mut Form) {
    let added = form.height.saturating_sub(super::HEIGHT);
    if added == 0 {
        return;
    }
    let row = button_row(form);
    let len = form.items.len().saturating_sub(usize::from(added - 1));
    form.items.truncate(len);
    for (index, item) in form.items.iter_mut().enumerate() {
        if item.y > row + added && index != SETTINGS_SUMMARY {
            item.y -= added;
        }
    }
    form.height -= added;
    if let Some(summary) = form.items.get_mut(SETTINGS_SUMMARY) {
        summary.y = row;
    }
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;
