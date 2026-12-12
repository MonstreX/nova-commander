//! far2l's keys on a place of its location menu (`Panel::ChangeDiskMenu`, `Mounts.cpp`): Del / Shift+Del
//! a mount point unmounted (`sUnmountPath`, `unmount.sh`: `umount`, forced `sudo umount -f`) after
//! "Device Removal" when the confirmations ask it; F4 / Ctrl+A the place's hot key (`Mounts::EditHotkey`,
//! "Assign location hot key"), kept by the place (far2l's `MountsHotkeys`: the other panel's folder and
//! home by their kind, the others by their path).

use crate::lang::msg;
use std::collections::BTreeMap;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::dialog::{ConfirmAction, Dialog, FormAction};
use crate::app::drive::actions::{DriveAction, MenuPlace};
use crate::app::drive::menu::DriveMenu;
use crate::app::form::Form;
use crate::app::{App, Side};
use crate::vfs::local::Drive;

/// Where a place's hot key is kept: far2l's ids of the other panel's folder and home, else its path.
pub(in crate::app) fn hotkey_name(drive: &Drive) -> String {
    match drive.location.as_ref().and_then(|place| place.note) {
        Some("Other panel") => "other".to_string(),
        Some("Home") => "home".to_string(),
        _ => drive.root.clone(),
    }
}

/// The places with the hot keys the user gave (far2l's `MountsHotkeys` over its defaults); an empty one
/// is none.
pub(in crate::app) fn hotkeyed(
    mut drives: Vec<Drive>,
    kept: &BTreeMap<String, String>,
) -> Vec<Drive> {
    for drive in &mut drives {
        let key = place_key(drive, kept);
        if let Some(place) = drive.location.as_mut() {
            place.hotkey = key;
        }
    }
    drives
}

/// A place's hot key: the user's, else far2l's default; a drive's letter.
pub(in crate::app) fn place_key(drive: &Drive, kept: &BTreeMap<String, String>) -> Option<char> {
    let Some(place) = drive.location.as_ref() else {
        return drive.letter;
    };
    match kept.get(&hotkey_name(drive)) {
        Some(key) => key.chars().next(),
        None => place.hotkey,
    }
}

impl App {
    /// far2l's keys of the location menu (its own and its bookmarks', `drive::menu::bookmarks`) and of
    /// the selected place; false for other keys or a drive.
    pub(in crate::app) fn location_key(&mut self, menu: &DriveMenu, key: KeyEvent) -> bool {
        if self.location_menu_key(menu, key) {
            return true;
        }
        let Some(drive) = (menu.drives.get(menu.selected)).filter(|d| d.location.is_some()) else {
            return false;
        };
        let place = MenuPlace {
            side: menu.side,
            selected: menu.selected,
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            // far2l's `PanelMenuItem::MOUNTPOINT`: a mount, not the root nor a place of its own.
            KeyCode::Delete if drive.root != "/" && is_mount(drive) => {
                let force = key.modifiers.contains(KeyModifiers::SHIFT);
                self.ask_unmount(drive.root.clone(), force, place);
            }
            KeyCode::F(4) => self.ask_location_hotkey(drive, place),
            KeyCode::Char('a' | 'A') if ctrl => self.ask_location_hotkey(drive, place),
            _ => return false,
        }
        true
    }

    /// `sUnmountPath`: "Device Removal" first when the confirmations ask it.
    fn ask_unmount(&mut self, path: String, force: bool, place: MenuPlace) {
        let action = DriveAction::Unmount { path, force };
        if !self.prefs.confirm_hotplug {
            return self.run_drive_action(action, place, false);
        }
        let DriveAction::Unmount { path, .. } = &action else {
            return;
        };
        let lines = vec![
            msg!(
                ChangeHotPlugDisconnectDriveQuestion,
                "Do you want to remove the device"
            )
            .to_string(),
            path.clone(),
        ];
        self.show_dialog(Dialog::Confirm {
            title: msg!(ChangeHotPlugDisconnectDriveTitle, "Device Removal").to_string(),
            lines,
            buttons: vec![msg!(DriveOk, "&Ok").text(), msg!(HCancel, "&Cancel").text()],
            focused: 0,
            danger: true,
            action: ConfirmAction::Drive(action, place),
        });
    }

    /// far2l's `Mounts::Unmount`: the program's own folder off the mount first (its `FarChDir`), the
    /// command in the user screen, where its output and `sudo`'s question are.
    pub(in crate::app) fn unmount(&mut self, path: &str, force: bool) {
        crate::platform::volumes::leave_mount(path);
        let line = crate::platform::volumes::unmount_line(path, force);
        self.run_in_user_screen(std::path::Path::new("/"), &line);
    }

    /// `Mounts::EditHotkey`: "Assign location hot key" with the place's path.
    fn ask_location_hotkey(&mut self, drive: &Drive, place: MenuPlace) {
        let current = drive.location.as_ref().and_then(|place| place.hotkey);
        let form = crate::app::plugins::hotkey_form(
            msg!(DriveAssignLocationHotKey, "Assign location hot key").text(),
            current,
            &drive.root,
        );
        self.show_dialog(Dialog::Form {
            form,
            action: FormAction::LocationHotkey {
                name: hotkey_name(drive),
                side: place.side,
                selected: place.selected,
            },
        });
    }

    /// Its OK keeps the key typed (empty or a space: none, kept so: far2l's `RemoveKey` brings no default
    /// back for it); the menu comes back.
    pub(in crate::app) fn finish_location_hotkey(
        &mut self,
        (name, side, selected): (String, Side, usize),
        form: &Form,
        button: Option<usize>,
    ) {
        if let Some(typed) = crate::app::plugins::hotkey_typed(form, button) {
            let key = typed.map(String::from).unwrap_or_default();
            self.config.location_menu.hotkeys.insert(name, key);
        }
        self.reopen_drive_menu(side, selected);
    }
}

/// A mount of the system's (with its device), not a place of the menu's own.
fn is_mount(drive: &Drive) -> bool {
    drive
        .location
        .as_ref()
        .is_some_and(|place| place.note.is_none())
}

#[cfg(test)]
#[path = "location_keys_tests.rs"]
pub(in crate::app) mod tests;
