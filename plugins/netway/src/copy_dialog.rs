//! NetBox's copy dialog (`WinSCPDialogs.cpp` `TCopyDialog`, `TWinSCPFileSystem::CopyDialog`) in its form
//! for the viewer and the editor (`coTempTransfer`, when the configuration asks for the dialog): "Copy",
//! the transfer settings in three lines, "Preset" (NetBox's presets and "Custom", which opens the transfer
//! settings), "Use same settings next time" (the settings kept as the defaults), "Transfer settings..."
//! (the transfer settings' dialog). F5 / F6 of a connected session's files go through the program's own
//! copy dialog (ADR-0037), which offers NetWay's "Transfer settings..." in its place.

use std::cell::RefCell;

use nc_plugin_sdk::{Controls, Dialog, DialogEvent, DialogItem, Host, Msg, msg};

use crate::copy_params::{Attrs, CopyParams};
use crate::options::{presets, save_copy_params};
use crate::transfer_settings;

/// The dialog's width (NetBox's `DlgLength`).
const WIDTH: usize = 78;

/// The transfer settings' lines (NetBox's lister, 3 rows) and their width (its box's less 4).
const INFO_ROWS: usize = 3;
const INFO_WIDTH: usize = WIDTH - 10;

/// NetBox's `NB_COPY_PARAM_CUSTOM_TITLE`.
pub const SETTINGS_TITLE: Msg = msg!(TransferSettings2, "Transfer settings");

/// What is copied for the viewer or the editor: its direction, moving or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Copying {
    /// To the server (the editor's copy going back), not from it.
    pub upload: bool,
    pub moving: bool,
}

impl Copying {
    /// What the direction cannot use.
    pub fn attrs(&self) -> Attrs {
        match self.upload {
            true => Attrs::upload(self.moving),
            false => Attrs::download(),
        }
    }
}

/// The items' places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slots {
    pub info: usize,
    pub preset: usize,
    pub reuse: usize,
    pub settings: usize,
    pub ok: usize,
}

pub const SLOTS: Slots = Slots {
    info: 1,
    preset: 6,
    reuse: 8,
    settings: 10,
    ok: 11,
};

/// NetBox's title: "Copy" or "Move".
pub fn title(moving: bool) -> &'static str {
    if moving {
        msg!(Move, "Move").text()
    } else {
        msg!(Copy, "Copy").text()
    }
}

/// FAR's `FarWrapText` of the settings' line into the lister's rows (the rest not shown).
pub fn info_lines(params: &CopyParams, attrs: Attrs) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in params.info(attrs).split(' ') {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= INFO_WIDTH => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines.resize(INFO_ROWS, String::new());
    lines
}

/// "Preset": NetBox's presets, then "Custom".
fn preset_lines() -> Vec<&'static str> {
    let mut lines: Vec<&str> = presets().iter().map(|(name, _)| *name).collect();
    lines.push(msg!(Custom, "Custom").text());
    lines
}

fn titled(title: &str) -> DialogItem {
    DialogItem {
        text: title.to_string(),
        ..DialogItem::separator()
    }
}

/// The dialog's items.
pub fn items(copying: Copying, params: &CopyParams) -> Vec<DialogItem> {
    let mut items = vec![titled(
        msg!(TransferSettings3, " Transfer settings ").text(),
    )];
    let attrs = copying.attrs();
    items.extend((info_lines(params, attrs).iter()).map(|line| DialogItem::text(line)));
    items.extend([
        DialogItem::separator(),
        DialogItem::text(msg!(Preset, "Preset").text()),
        DialogItem::list(&preset_lines(), 0),
        DialogItem::separator(),
        DialogItem::check(
            msg!(UseSameSettingsNextTime, "Use &same settings next time").text(),
            false,
        ),
        DialogItem::separator(),
        DialogItem::button(msg!(TransferSettings4, "Transfer settin&gs...").text()).no_close(),
        DialogItem::button(msg!(Ok3, "&Ok").text()).default_button(),
        DialogItem::button(msg!(Cancel2, "&Cancel").text()),
    ]);
    items
}

/// The settings shown anew in the lister.
fn show_info(controls: &mut Controls, params: &CopyParams, attrs: Attrs) {
    for (row, line) in info_lines(params, attrs).iter().enumerate() {
        controls.set_text(SLOTS.info + row, line);
    }
}

/// NetBox's `PresetComboChange` (as the list is left) and `CustomCopyParam`: a preset's settings, or
/// "Custom"'s dialog over the settings now.
fn choose_preset(host: &Host, chosen: usize, params: &mut CopyParams, copying: Copying) {
    let presets = presets();
    match presets.get(chosen) {
        Some((_, preset)) => *params = preset.clone(),
        None => custom(host, params, copying),
    }
}

/// NetBox's `CustomCopyParam`: the transfer settings' dialog.
fn custom(host: &Host, params: &mut CopyParams, copying: Copying) {
    let attrs = copying.attrs();
    if let Some(changed) = transfer_settings::ask(host, SETTINGS_TITLE.text(), params, attrs, true)
    {
        *params = changed;
    }
}

/// The copy dialog of `copying`: the settings it was closed with on OK, none on Cancel or Esc. "Use same
/// settings next time" keeps the settings.
pub fn ask(host: &Host, copying: Copying, params: &CopyParams) -> Option<CopyParams> {
    let attrs = copying.attrs();
    let dialog = Dialog::new(title(copying.moving), items(copying, params));
    let current = RefCell::new(params.clone());
    // The preset as the list was entered: NetBox's takes the line chosen at each leaving, which set the
    // "Default" preset back over custom settings when the list was only passed by.
    let entered = std::cell::Cell::new(0);
    let closed = host.dialog_with(&dialog, |event, controls| match event {
        DialogEvent::Focus(item) if item == SLOTS.preset => {
            entered.set(controls.value(item).state);
            true
        }
        DialogEvent::Unfocus(item) if item == SLOTS.preset => {
            let state = controls.value(item).state;
            if state != entered.get() {
                let chosen = usize::try_from(state).unwrap_or(0);
                choose_preset(host, chosen, &mut current.borrow_mut(), copying);
                show_info(controls, &current.borrow(), attrs);
            }
            true
        }
        DialogEvent::Button(item) if item == SLOTS.settings => {
            custom(host, &mut current.borrow_mut(), copying);
            show_info(controls, &current.borrow(), attrs);
            true
        }
        _ => true,
    });
    if closed.button != Some(SLOTS.ok) {
        return None;
    }
    let params = current.into_inner();
    let reuse = closed.values.get(SLOTS.reuse).cloned().unwrap_or_default();
    if reuse.checked() {
        save_copy_params(host, &params);
    }
    Some(params)
}

#[cfg(test)]
#[path = "copy_dialog_tests.rs"]
mod tests;
