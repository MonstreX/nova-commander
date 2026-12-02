//! The drive menu's Del (`far/diskmenu.cpp`, `DisconnectDrive`): the question for a SUBST drive, a
//! virtual disk, a network drive (with "Reconnect at logon") or the media to eject, from what is read
//! of the drive on a worker first.

use super::super::App;
use super::super::dialog::{ConfirmAction, Dialog, FormAction};
use super::super::form::{Control, Form, Item};
use super::{DriveAction, MenuPlace};
use crate::lang::msg;
use crate::platform;
use crate::platform::volumes::DriveKind;
use crate::vfs::local::{Drive, can_be_virtual, drive_name};

impl App {
    /// Del: FAR's `DisconnectDrive`.
    pub(in crate::app) fn drive_delete(&mut self, place: MenuPlace, drive: &Drive) {
        if drive.letter.is_none() {
            return self.back_to_drive_menu(place);
        }
        let drive = drive.clone();
        self.wait_for(Vec::new(), move || {
            let facts = DeleteFacts::read(&drive);
            Box::new(move |app: &mut App| app.drive_delete_asks(place, &drive, facts))
        });
        self.label_waiting(msg!(DriveDisconnectingTheDrive, "Disconnecting the drive…").text());
    }

    /// Del once the drive was looked at: the question, or the ejection at once.
    fn drive_delete_asks(&mut self, place: MenuPlace, drive: &Drive, facts: DeleteFacts) {
        let root = drive.root.clone();
        if let Some(folder) = facts.subst {
            if !self.prefs.confirm_subst {
                return self.run_drive_action(DriveAction::RemoveSubst(root), place, true);
            }
            return self.show_dialog(Dialog::Confirm {
                title: msg!(ChangeSUBSTDisconnectDriveTitle, "Substituted disk deletion")
                    .to_string(),
                lines: vec![
                    msg!(ChangeSUBSTDisconnectDriveQuestion, "Delete SUBST-disk {0}?")
                        .fill(&[&drive_name(&root)]),
                    msg!(ChangeDriveDisconnectMapped, "The drive is mapped to:").to_string(),
                    folder,
                ],
                buttons: vec![msg!(Yes, "Yes").text(), msg!(No, "No").text()],
                focused: 0,
                danger: true,
                action: ConfirmAction::Drive(DriveAction::RemoveSubst(root), place),
            });
        }
        if drive.kind == DriveKind::Remote {
            if !self.prefs.confirm_connection {
                let forget = !facts.reconnect;
                let action = DriveAction::Disconnect { root, forget };
                return self.run_drive_action(action, place, true);
            }
            return self.ask_disconnect(place, drive, facts.share, facts.reconnect);
        }
        if let Some(file) = facts.image {
            if !self.prefs.confirm_virtual {
                return self.run_drive_action(DriveAction::DetachVirtual(root), place, true);
            }
            // FAR's `remove_virtual`.
            return self.show_dialog(Dialog::Confirm {
                title: msg!(ChangeVHDDisconnectDriveTitle, "Virtual disk detaching").to_string(),
                lines: vec![
                    msg!(ChangeVHDDisconnectDriveQuestion, "Detach virtual disk {0}?")
                        .fill(&[&drive_name(&root)]),
                    msg!(ChangeDriveDisconnectMapped, "The drive is mapped to:").to_string(),
                    file,
                ],
                buttons: vec![msg!(Yes, "Yes").text(), msg!(No, "No").text()],
                focused: 0,
                danger: true,
                action: ConfirmAction::Drive(DriveAction::DetachVirtual(root), place),
            });
        }
        match drive.kind {
            DriveKind::CdRom => self.run_drive_action(
                DriveAction::Eject {
                    root,
                    removable: false,
                },
                place,
                true,
            ),
            DriveKind::Removable if facts.ejectable => self.run_drive_action(
                DriveAction::Eject {
                    root,
                    removable: true,
                },
                place,
                true,
            ),
            _ => self.back_to_drive_menu(place),
        }
    }

    /// FAR's `MessageRemoveConnection`: "Reconnect at logon" only for a connection that is restored at
    /// logon; a drive that is not connected now is forgotten.
    fn ask_disconnect(&mut self, place: MenuPlace, drive: &Drive, share: String, reconnect: bool) {
        let question = msg!(
            ChangeDriveDisconnectQuestion,
            "Disconnect from the drive {0}?"
        )
        .fill(&[&drive_name(&drive.root)]);
        let lines = [
            question,
            msg!(ChangeDriveDisconnectMapped, "The drive is mapped to:").to_string(),
            share,
        ];
        let width = lines.iter().map(|line| line.chars().count()).max();
        let width = u16::try_from(width.unwrap_or(0)).unwrap_or(60).max(30);
        let centred = |text: &String, y| {
            let length = u16::try_from(text.chars().count()).unwrap_or(width);
            Item::new(
                5 + (width - length.min(width)) / 2,
                y,
                Control::Label(text.clone()),
            )
        };
        let mut items: Vec<Item> = lines
            .iter()
            .zip(2u16..)
            .map(|(line, y)| centred(line, y))
            .collect();
        items.push(Item::new(0, 5, Control::Separator));
        let mut y = 6;
        let reconnect_item = reconnect.then(|| {
            let check = Control::Check {
                label: msg!(ChangeDriveDisconnectReconnect, "&Reconnect at logon").to_string(),
                checked: true,
            };
            items.push(Item::new(5, 6, check));
            items.push(Item::new(0, 7, Control::Separator));
            y = 8;
            items.len() - 2
        });
        let button = |label: &str, default| Control::Button {
            label: label.to_string(),
            default,
        };
        let yes = items.len();
        items.push(Item::new(0, y, button(msg!(Yes, "Yes").text(), true)));
        items.push(Item::new(0, y, button(msg!(No, "No").text(), false)));
        let form = Form::new(
            msg!(ChangeDriveDisconnectTitle, "Disconnect network drive").text(),
            width + 10,
            y + 3,
            items,
        )
        .warning();
        self.show_dialog(Dialog::Form {
            form,
            action: FormAction::Disconnect {
                root: drive.root.clone(),
                place,
                yes,
                reconnect: reconnect_item,
            },
        });
    }

    /// The disconnect dialog closed: Yes disconnects, unchecked "Reconnect at logon" forgets it.
    pub(in crate::app) fn finish_disconnect(
        &mut self,
        form: &Form,
        button: Option<usize>,
        (root, place, yes, reconnect): (String, MenuPlace, usize, Option<usize>),
    ) {
        if button != Some(yes) {
            return self.back_to_drive_menu(place);
        }
        let forget = reconnect.is_none_or(|item| !form.is_checked(item));
        self.run_drive_action(DriveAction::Disconnect { root, forget }, place, true);
    }
}

/// What Del needs to know of a drive before it asks: the SUBST folder, the share and whether the
/// connection is restored at logon, the image file of a virtual disk, whether the media can be ejected.
struct DeleteFacts {
    subst: Option<String>,
    image: Option<String>,
    share: String,
    reconnect: bool,
    ejectable: bool,
}

impl DeleteFacts {
    /// Reads only what the drive's kind asks for (on a worker: a network drive may take its time).
    fn read(drive: &Drive) -> Self {
        let subst = (drive.subst.clone()).or_else(|| platform::volumes::subst_target(&drive.root));
        let remote = subst.is_none() && drive.kind == DriveKind::Remote;
        let share = (drive.associated_path.clone())
            .filter(|_| remote)
            .or_else(|| {
                remote
                    .then(|| platform::volumes::network_name(&drive.root))
                    .flatten()
            });
        // FAR looks for an image on Del whatever the menu's options.
        let image = (subst.is_none() && can_be_virtual(drive.kind))
            .then(|| {
                (drive.image.clone()).or_else(|| platform::volumes::virtual_disk_file(&drive.root))
            })
            .flatten();
        Self {
            reconnect: remote
                && !drive.disconnected
                && platform::volumes::is_persistent_network_drive(&drive.root),
            ejectable: subst.is_none()
                && drive.kind == DriveKind::Removable
                && platform::volumes::is_ejectable_media(&drive.root),
            share: share.unwrap_or_default(),
            subst,
            image,
        }
    }
}
