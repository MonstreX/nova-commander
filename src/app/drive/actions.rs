//! What the drive menu does to a drive (`far/diskmenu.cpp`): Del disconnects a network drive (asking
//! "Reconnect at logon"), deletes a SUBST drive, detaches a virtual disk or ejects a CD or a card;
//! Shift+Del removes a USB device safely (a virtual disk is detached); Ins loads the media or connects
//! a remembered network drive; Shift+F6 changes the label. A failure is retried once after the process
//! leaves the drive (FAR's `GoHome`), then offers Retry. The menu comes back after each of them, at the
//! same line.

use crate::lang::msg;
use std::io;

use crate::app::App;
use crate::app::command::Side;
use crate::app::dialog::{ConfirmAction, Dialog, InputAction};
use crate::app::line_input::LineInput;
use crate::app::waiting::{Then, WAITING_FOR_DISK};
use crate::platform;
use crate::platform::volumes::DriveKind;
use crate::platform::volumes::{HotplugDevice, VolumeFacts};
use crate::vfs::local::{Drive, can_be_virtual, drive_name};

/// Something done to a drive (at its root, `C:\`), kept to be retried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriveAction {
    Disconnect {
        root: String,
        forget: bool,
    },
    RemoveSubst(String),
    DetachVirtual(String),
    Eject {
        root: String,
        removable: bool,
    },
    RemoveDevice {
        root: String,
        device: HotplugDevice,
    },
    Load(String),
    /// Without a login: as the connection was saved.
    Connect {
        root: String,
        share: String,
        login: Option<login::Login>,
    },
    Label {
        root: String,
        label: String,
    },
    /// far2l's `Mounts::Unmount` of a location menu's mount point (`unmount.sh`): `umount`, or forced by
    /// `sudo umount -f` (Shift+Del); run in the user screen, where `sudo` asks its password.
    Unmount {
        path: String,
        force: bool,
    },
}

/// Where the drive menu comes back: its side and line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuPlace {
    pub side: Side,
    pub selected: usize,
}

impl DriveAction {
    fn run(&self) -> io::Result<()> {
        match self {
            Self::Disconnect { root, forget } => {
                platform::volumes::disconnect_network_drive(root, *forget)
            }
            Self::RemoveSubst(root) => platform::volumes::remove_subst(root),
            Self::DetachVirtual(root) => platform::volumes::detach_virtual_disk(root),
            Self::Eject { root, removable } => platform::volumes::eject_media(root, *removable),
            Self::RemoveDevice { device, .. } => platform::volumes::remove_hotplug_device(device),
            Self::Load(root) => platform::volumes::load_media(root),
            Self::Connect { root, share, login } => {
                let login =
                    (login.as_ref()).map(|login| (login.user.as_str(), login.password.as_str()));
                platform::volumes::connect_network_drive(root, share, login)
            }
            Self::Label { root, label } => platform::volumes::set_volume_label(root, label),
            // Run in the user screen instead (`App::unmount`), never on a worker.
            Self::Unmount { .. } => Ok(()),
        }
    }

    fn root(&self) -> &str {
        match self {
            Self::Disconnect { root, .. }
            | Self::RemoveSubst(root)
            | Self::DetachVirtual(root)
            | Self::Eject { root, .. }
            | Self::RemoveDevice { root, .. }
            | Self::Load(root)
            | Self::Connect { root, .. }
            | Self::Label { root, .. }
            | Self::Unmount { path: root, .. } => root,
        }
    }

    /// FAR's `Item.Operation` texts; loading, connecting and labels have none.
    fn failure(&self) -> Option<&'static str> {
        match self {
            Self::Disconnect { .. } => {
                Some(msg!(ChangeDriveCannotDisconnect, "Cannot disconnect").text())
            }
            Self::RemoveSubst(_) => Some(
                msg!(
                    ChangeDriveCannotDelSubst,
                    "Cannot delete a substituted disk"
                )
                .text(),
            ),
            Self::DetachVirtual(_) => {
                Some(msg!(ChangeDriveCannotDetach, "Cannot detach a virtual disk").text())
            }
            Self::Eject { .. } => {
                Some(msg!(ChangeCouldNotEjectMedia, "Could not eject media from drive").text())
            }
            Self::RemoveDevice { .. } => Some(
                msg!(
                    ChangeCouldNotEjectHotPlugMedia,
                    "Cannot remove a device for drive"
                )
                .text(),
            ),
            _ => None,
        }
    }

    /// FAR's message while it runs: loading and connecting wait for the disk; the others show none.
    fn waiting_lines(&self) -> Vec<String> {
        match self {
            Self::Load(_) | Self::Connect { .. } => vec![WAITING_FOR_DISK.to_string()],
            _ => Vec::new(),
        }
    }

    /// The drive as the error names it: `C:`; a label's error names the root, `C:\`.
    fn drive_name(&self) -> String {
        match self {
            Self::Label { root, .. } => root.clone(),
            _ => drive_name(self.root()),
        }
    }
}

impl App {
    /// Shift+Del: FAR's `RemoveHotplugDrive`, asking first. A virtual disk is detached instead, without
    /// a question, as FAR does (removing it as a device would leave its file locked until a restart).
    pub(in crate::app) fn drive_remove_device(&mut self, place: MenuPlace, drive: &Drive) {
        let root = drive.root.clone();
        let image = drive.image.is_some();
        let kind = drive.kind;
        self.wait_for(Vec::new(), move || {
            let image = image
                || (can_be_virtual(kind) && platform::volumes::virtual_disk_file(&root).is_some());
            let found = (!image)
                .then(|| platform::volumes::hotplug_device(&root))
                .flatten()
                .map(|device| (disks_of(&device, &root), device));
            Box::new(move |app: &mut App| match found {
                _ if image => app.run_drive_action(DriveAction::DetachVirtual(root), place, true),
                Some((letters, device)) => app.ask_remove_device(place, root, device, &letters),
                None => app.back_to_drive_menu(place),
            })
        });
        self.label_waiting(msg!(DriveRemovingTheDevice, "Removing the device…").text());
    }

    /// FAR's question before a device goes.
    fn ask_remove_device(
        &mut self,
        place: MenuPlace,
        root: String,
        device: HotplugDevice,
        letters: &[String],
    ) {
        if !self.prefs.confirm_hotplug {
            let action = DriveAction::RemoveDevice { root, device };
            return self.run_drive_action(action, place, true);
        }
        let mut lines = vec![
            msg!(
                ChangeHotPlugDisconnectDriveQuestion,
                "Do you want to remove the device"
            )
            .to_string(),
            device.description.clone(),
        ];
        if !device.friendly_name.is_empty()
            && !device
                .friendly_name
                .eq_ignore_ascii_case(&device.description)
        {
            lines.push(device.friendly_name.clone());
        }
        lines.push(msg!(HotPlugDisks, "(disk(s): {0})").fill(&[&letters.join(", ")]));
        self.show_dialog(Dialog::Confirm {
            title: msg!(ChangeHotPlugDisconnectDriveTitle, "Device Removal").to_string(),
            lines,
            buttons: vec![
                msg!(HRemove, "R&emove").text(),
                msg!(HCancel, "&Cancel").text(),
            ],
            focused: 0,
            danger: true,
            action: ConfirmAction::Drive(DriveAction::RemoveDevice { root, device }, place),
        });
    }

    /// Ins: FAR loads the media of a CD or removable drive and connects a remembered network drive.
    pub(in crate::app) fn drive_insert(&mut self, place: MenuPlace, drive: &Drive) {
        if drive.letter.is_none() {
            return self.back_to_drive_menu(place);
        }
        let root = drive.root.clone();
        match drive.kind {
            DriveKind::Removable | DriveKind::CdRom => {
                self.run_drive_action(DriveAction::Load(root), place, false);
            }
            DriveKind::Remote if drive.disconnected => {
                let known = drive.associated_path.clone();
                self.wait_for(vec![WAITING_FOR_DISK.to_string()], move || {
                    let share = known.or_else(|| platform::volumes::network_name(&root));
                    let share = share.unwrap_or_default();
                    let action = DriveAction::Connect {
                        root,
                        share,
                        login: None,
                    };
                    Box::new(move |app: &mut App| app.run_drive_action(action, place, false))
                });
            }
            _ => self.back_to_drive_menu(place),
        }
    }

    /// Shift+F6: FAR's `rename_volume`.
    pub(in crate::app) fn drive_ask_label(&mut self, place: MenuPlace, drive: &Drive) {
        let root = drive.root.clone();
        self.wait_for(Vec::new(), move || {
            // The error is the worker's own: read before anything else can change it.
            let facts = platform::volumes::volume_facts(&root).ok_or_else(io::Error::last_os_error);
            Box::new(move |app: &mut App| app.ask_label(place, root, facts))
        });
        self.label_waiting(msg!(DriveReadingTheVolumeLabel, "Reading the volume label…").text());
    }

    fn ask_label(&mut self, place: MenuPlace, root: String, facts: io::Result<VolumeFacts>) {
        let facts = match facts {
            Ok(facts) => facts,
            Err(error) => {
                return self.show_dialog(Dialog::Confirm {
                    title: msg!(Error, "Error").to_string(),
                    lines: vec![error.to_string()],
                    buttons: vec![msg!(Ok, "OK").text()],
                    focused: 0,
                    danger: true,
                    action: ConfirmAction::BackToDriveMenu(place),
                });
            }
        };
        self.show_dialog(Dialog::Input {
            title: msg!(InfoDiskLabel, "Volume label").to_string(),
            prompt: String::new(),
            input: LineInput::with_text(&facts.label),
            action: InputAction::VolumeLabel { root, place },
        });
    }

    /// Does `action` on a worker; `retry_away` moves the process off the drive and tries once more
    /// first, as FAR sends its panels home. A failure asks Retry / Cancel; the menu comes back.
    pub(in crate::app) fn run_drive_action(
        &mut self,
        action: DriveAction,
        place: MenuPlace,
        retry_away: bool,
    ) {
        if let DriveAction::Unmount { path, force } = action {
            return self.unmount(&path, force);
        }
        // Esc: the notice, then the menu back (as after the action).
        let back = ConfirmAction::BackToDriveMenu(place);
        self.wait_for_back(action.waiting_lines(), back, move || -> Then {
            let mut result = action.run();
            if result.is_err() && retry_away {
                leave_drive(action.root());
                result = action.run();
            }
            Box::new(move |app: &mut App| app.drive_action_ended(action, place, result))
        });
    }

    fn drive_action_ended(
        &mut self,
        action: DriveAction,
        place: MenuPlace,
        result: io::Result<()>,
    ) {
        match result {
            Ok(()) => self.drive_action_done(action, place),
            // FAR's `ConnectToNetworkResource`: its own dialog asks for the name and password.
            Err(error) if platform::volumes::credentials_refused(&error) => match action {
                DriveAction::Connect { root, share, .. } => {
                    self.ask_network_login(root, share, place);
                }
                action => self.drive_action_failed(action, place, &error),
            },
            Err(error) => self.drive_action_failed(action, place, &error),
        }
    }

    fn drive_action_failed(&mut self, action: DriveAction, place: MenuPlace, error: &io::Error) {
        let mut lines: Vec<String> = action.failure().map(str::to_string).into_iter().collect();
        lines.push(action.drive_name());
        lines.push(error.to_string());
        self.show_dialog(Dialog::Confirm {
            title: msg!(Error, "Error").to_string(),
            lines,
            buttons: vec![
                msg!(HRetry, "&Retry").text(),
                msg!(HCancel, "&Cancel").text(),
            ],
            focused: 0,
            danger: true,
            action: ConfirmAction::Drive(action, place),
        });
    }

    fn drive_action_done(&mut self, action: DriveAction, place: MenuPlace) {
        let DriveAction::RemoveDevice { device, .. } = action else {
            self.reread_panels();
            return self.back_to_drive_menu(place);
        };
        // FAR's MChangeHotPlugNotify1/2.
        self.show_dialog(Dialog::Confirm {
            title: msg!(ChangeHotPlugDisconnectDriveTitle, "Device Removal").to_string(),
            lines: vec![
                msg!(ChangeHotPlugNotify1, "The device").to_string(),
                device.description,
                device.friendly_name,
                msg!(ChangeHotPlugNotify2, "can now be safely removed").to_string(),
            ],
            buttons: vec![msg!(Ok, "OK").text()],
            focused: 0,
            danger: false,
            action: ConfirmAction::BackToDriveMenu(place),
        });
    }

    pub(in crate::app) fn back_to_drive_menu(&mut self, place: MenuPlace) {
        self.reopen_drive_menu(place.side, place.selected);
    }

    /// A drive dialog closed without its action (Esc, No, Cancel): the menu comes back.
    pub(in crate::app) fn drive_dialog_cancelled(&mut self, dialog: &Dialog) {
        match dialog {
            Dialog::Confirm {
                action:
                    ConfirmAction::Drive(_, place)
                    | ConfirmAction::DriveLink(_, place)
                    | ConfirmAction::BackToDriveMenu(place),
                ..
            }
            | Dialog::Input {
                action: InputAction::VolumeLabel { place, .. },
                ..
            } => self.back_to_drive_menu(*place),
            Dialog::Confirm {
                action: ConfirmAction::BackToDialog(back),
                ..
            } => self.show_dialog((**back).clone()),
            // Esc on the question about tasks that do not stop: Back.
            Dialog::Confirm {
                action: ConfirmAction::QuitNotStopping,
                ..
            } => self.stay_after_not_stopping(),
            // far2l: anything but Change leaves the link and sets the rest.
            Dialog::Confirm {
                action: ConfirmAction::LinkTargetMissing(request, menu),
                ..
            } => self.answer_link_target((**request).clone(), *menu, false),
            _ => {}
        }
    }
}

/// The whole device goes: every drive on it is named (FAR's `GetDisksForDevice`).
fn disks_of(device: &HotplugDevice, root: &str) -> Vec<String> {
    platform::volumes::volume_roots()
        .into_iter()
        .filter(|other| other.letter.is_some())
        .filter(|other| {
            platform::files::same_path(&other.path, root)
                || platform::volumes::hotplug_device(&other.path).as_ref() == Some(device)
        })
        .map(|other| drive_name(&other.path))
        .collect()
}

/// FAR's `GoHome`: its panels hold the process's folder; here the process's own folder is moved to the
/// root of the program's drive when it is on the drive at `root`.
fn leave_drive(root: &str) {
    let on_drive = std::env::current_dir().is_ok_and(|dir| {
        crate::app::drive::menu::root_key(&dir) == crate::app::drive::menu::root_key(root.as_ref())
    });
    let home = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.ancestors().last().map(std::path::Path::to_path_buf));
    if on_drive && let Some(home) = home {
        // Only a better chance for the retry; nothing to report when it fails.
        let _ = std::env::set_current_dir(home);
    }
}

mod delete;

mod login;

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;
