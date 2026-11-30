//! far2l's keys on a place of the location menu: the hot keys kept by place, the unmount's command, Del
//! on a mount asking "Device Removal" first, nothing on a place of the menu's own; F4's dialog keeping
//! the key typed.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::Overlay;
use crate::app::fileops::tests::app_in;
use crate::platform::volumes::DriveKind;
use crate::vfs::local::Location;

/// A place of the location menu: `note` one of the menu's own (`Other panel`, `Home`, `Root`), none for a
/// mount.
fn place(path: &str, hotkey: Option<char>, note: Option<&'static str>) -> Drive {
    Drive {
        root: path.to_string(),
        letter: None,
        kind: DriveKind::Fixed,
        disconnected: false,
        subst: None,
        image: None,
        drive_type: None,
        label: None,
        file_system: None,
        size: None,
        associated_path: None,
        volume_read: false,
        location: Some(Location {
            hotkey,
            note,
            device: String::new(),
            state: ' ',
            written: None,
            columns: None,
            available: None,
        }),
    }
}

/// The location menu's places: the other panel's folder, home, the root, a mount.
pub(in crate::app) fn places() -> Vec<Drive> {
    vec![
        place("/tmp/other", Some('-'), Some("Other panel")),
        place("/home/me", Some('~'), Some("Home")),
        place("/", Some('/'), None),
        place("/mnt/usb", None, None),
    ]
}

fn hotkeys(drives: &[Drive]) -> Vec<Option<char>> {
    (drives.iter())
        .map(|drive| drive.location.as_ref().unwrap().hotkey)
        .collect()
}

#[test]
fn hot_keys_are_kept_by_place_over_far2ls_defaults() {
    let kept = BTreeMap::from([
        ("other".to_string(), "o".to_string()),
        ("home".to_string(), String::new()),
        ("/mnt/usb".to_string(), "u".to_string()),
    ]);
    let drives = hotkeyed(places(), &kept);
    assert_eq!(hotkeys(&drives), [Some('o'), None, Some('/'), Some('u')]);
    assert_eq!(hotkey_name(&drives[0]), "other", "whatever its folder");
    assert_eq!(hotkey_name(&drives[3]), "/mnt/usb");
}

#[test]
fn the_unmount_is_far2ls_script() {
    use crate::platform::volumes::unmount_line;
    if !crate::platform::volumes::LOCATION_MENU {
        return; // FAR's drive menu: nothing is unmounted from it
    }
    assert_eq!(unmount_line("/mnt/usb", false), "umount '/mnt/usb'");
    assert_eq!(
        unmount_line("/media/it's mine", true),
        r"sudo umount -f '/media/it'\''s mine'"
    );
}

fn menu_on(app: &mut App, line: usize) {
    app.show_drive_menu(Side::Left, places(), line);
    let Some(Overlay::DriveMenu(menu)) = &mut app.overlay else {
        panic!("the menu");
    };
    menu.selected = line;
}

/// `key` pressed in the drive menu up.
pub(in crate::app) fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    let Some(Overlay::DriveMenu(menu)) = app.overlay.take() else {
        panic!("the drive menu");
    };
    app.handle_drive_menu_key(menu, KeyEvent::new(code, modifiers));
}

fn dialog_title(app: &App) -> String {
    match &app.overlay {
        Some(Overlay::Dialog(Dialog::Confirm { title, .. })) => title.clone(),
        Some(Overlay::Dialog(Dialog::Form { form, .. })) => form.title.clone(),
        _ => panic!("a dialog"),
    }
}

#[test]
fn del_on_a_mount_asks_device_removal_and_on_a_place_of_its_own_does_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    menu_on(&mut app, 3);
    press(&mut app, KeyCode::Delete, KeyModifiers::NONE);
    assert_eq!(dialog_title(&app), "Device Removal");
    let Some(Overlay::Dialog(Dialog::Confirm { lines, action, .. })) = &app.overlay else {
        panic!("the question");
    };
    assert_eq!(lines[1], "/mnt/usb");
    assert!(matches!(
        action,
        ConfirmAction::Drive(DriveAction::Unmount { force: false, .. }, _)
    ));
    menu_on(&mut app, 3);
    press(&mut app, KeyCode::Delete, KeyModifiers::SHIFT);
    let Some(Overlay::Dialog(Dialog::Confirm { action, .. })) = &app.overlay else {
        panic!("the question");
    };
    assert!(matches!(
        action,
        ConfirmAction::Drive(DriveAction::Unmount { force: true, .. }, _)
    ));
    for line in [1, 2] {
        menu_on(&mut app, line);
        press(&mut app, KeyCode::Delete, KeyModifiers::NONE);
        assert!(
            matches!(app.overlay, Some(Overlay::DriveMenu(_))),
            "home and the root are no mount to unmount"
        );
    }
}

#[test]
fn f4_assigns_a_places_hot_key() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    menu_on(&mut app, 3);
    press(&mut app, KeyCode::F(4), KeyModifiers::NONE);
    assert_eq!(dialog_title(&app), "Assign location hot key");
    let Some(Overlay::Dialog(Dialog::Form { form, action })) = app.overlay.take() else {
        panic!("the dialog");
    };
    let FormAction::LocationHotkey {
        name,
        side,
        selected,
    } = action
    else {
        panic!("the place's");
    };
    let mut form = form;
    form.set_masked_text(1, "u");
    app.finish_location_hotkey((name, side, selected), &form, Some(4));
    assert_eq!(
        app.config
            .location_menu
            .hotkeys
            .get("/mnt/usb")
            .map(String::as_str),
        Some("u")
    );
}
