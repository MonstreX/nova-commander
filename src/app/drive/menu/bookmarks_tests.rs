//! far2l's bookmarks in its location menu: the lists with a folder after the places and "Bookmarks",
//! Ctrl+8 and Ctrl+6, Enter and the digit going on the menu's panel, Del, F4 and Ins with the menu back.

use std::path::Path;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::Side;
use crate::app::drive::location_keys::tests::{places, press};
use crate::app::shortcuts::tests::{app, shortcut, wait_in};
use crate::app::shortcuts_menu::ShortcutMenu;
use crate::app::waiting::finish_waiting;
use crate::settings::FolderShortcut;

fn title(name: &str) -> FolderShortcut {
    FolderShortcut {
        name: name.to_string(),
        folder: String::new(),
    }
}

/// An app with list 2 of one folder (`one`), list 5 of a title and `two`, list 7 of a separator alone;
/// its location menu for `side` open at `line`.
fn menu_app(side: Side, line: usize) -> (tempfile::TempDir, App) {
    let (temp, mut app) = app();
    app.shortcuts.lists[2] = vec![shortcut(&temp.path().join("one"))];
    app.shortcuts.lists[5] = vec![title("Work"), shortcut(&temp.path().join("two"))];
    app.shortcuts.lists[7] = vec![title("--")];
    app.show_drive_menu(side, places(), line);
    (temp, app)
}

fn menu(app: &App) -> &DriveMenu {
    let Some(Overlay::DriveMenu(menu)) = &app.overlay else {
        panic!("the drive menu");
    };
    menu
}

fn shortcuts(app: &App) -> &ShortcutMenu {
    let Some(Overlay::Shortcuts(menu)) = &app.overlay else {
        panic!("the folder shortcuts");
    };
    menu
}

#[test]
fn the_lists_with_a_folder_come_after_the_places_and_bookmarks() {
    let (temp, mut app) = menu_app(Side::Left, 0);
    let shown = menu(&app);
    let lists: Vec<usize> = shown
        .bookmarks
        .iter()
        .map(|bookmark| bookmark.list)
        .collect();
    assert_eq!(lists, [2, 5], "the separator's list has no folder");
    assert_eq!(
        Path::new(&shown.bookmarks[1].folder),
        temp.path().join("two"),
        "the list's first folder, its title aside"
    );
    assert_eq!(shown.bookmarks[0].hotkey(), Some('2'));
    assert!(!shown.choosable(4), "the separator");
    assert_eq!(shown.bookmark_at(5).map(|bookmark| bookmark.list), Some(2));
    assert_eq!(shown.plugins_separator(), 7);
    assert_eq!(shown.step(3, true), 5, "past the separator");
    app.config.location_menu.show_bookmarks = false;
    app.show_drive_menu(Side::Left, places(), 0);
    assert!(menu(&app).bookmarks.is_empty(), "Ctrl+8 hid them");
    let mut drive = places().remove(3);
    drive.location = None;
    app.config.location_menu.show_bookmarks = true;
    app.show_drive_menu(Side::Left, vec![drive], 0);
    assert!(menu(&app).bookmarks.is_empty(), "none in FAR's drive menu");
}

#[test]
fn ctrl_6_and_ctrl_8_show_or_hide_the_mounts_and_the_bookmarks() {
    let (_temp, mut app) = menu_app(Side::Left, 1);
    let columns = app.config.drive_columns;
    press(&mut app, KeyCode::Char('6'), KeyModifiers::CONTROL);
    finish_waiting(&mut app);
    assert!(!app.config.location_menu.show_mounts);
    app.show_drive_menu(Side::Left, places(), 1);
    press(&mut app, KeyCode::Char('8'), KeyModifiers::CONTROL);
    finish_waiting(&mut app);
    assert!(!app.config.location_menu.show_bookmarks);
    assert_eq!(
        app.config.drive_columns, columns,
        "not FAR's Ctrl+6, Ctrl+8"
    );
    assert!(matches!(app.overlay, Some(Overlay::DriveMenu(_))), "back");
}

#[test]
fn enter_and_the_digit_go_there_on_the_menus_panel() {
    let (temp, mut app) = menu_app(Side::Right, 5);
    app.active = Side::Left;
    press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    wait_in(&mut app, 1, &temp.path().join("one"));
    // A list of several is shown to choose from, for the same panel.
    app.show_drive_menu(Side::Right, places(), 0);
    press(&mut app, KeyCode::Char('5'), KeyModifiers::NONE);
    assert_eq!(shortcuts(&app).list, Some(5));
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    wait_in(&mut app, 1, &temp.path().join("two"));
    // A place with the digit for its key keeps it.
    let kept = &mut app.config.location_menu.hotkeys;
    kept.insert("/mnt/usb".to_string(), "2".to_string());
    app.show_drive_menu(Side::Right, places(), 0);
    assert!(menu(&app).bookmark_of_key('2').is_none(), "the place's");
    assert_eq!(menu(&app).bookmark_of_key('5').map(|it| it.list), Some(5));
}

#[test]
fn del_clears_a_list_of_one_and_opens_a_longer_one() {
    let (_temp, mut app) = menu_app(Side::Left, 5);
    press(&mut app, KeyCode::Delete, KeyModifiers::NONE);
    assert!(app.shortcuts.lists[2].is_empty());
    finish_waiting(&mut app);
    assert!(matches!(app.overlay, Some(Overlay::DriveMenu(_))), "back");
    app.show_drive_menu(Side::Left, places(), 5);
    assert_eq!(menu(&app).bookmark_at(5).map(|it| it.list), Some(5));
    press(&mut app, KeyCode::Delete, KeyModifiers::NONE);
    let list = shortcuts(&app);
    assert_eq!((list.list, list.raw), (Some(5), true), "opened to change");
    assert_eq!(app.shortcuts.lists[5].len(), 2, "nothing taken out");
}

#[test]
fn f4_and_ins_open_the_shortcuts_and_esc_brings_the_menu_back() {
    let (_temp, mut app) = menu_app(Side::Right, 6);
    press(&mut app, KeyCode::F(4), KeyModifiers::NONE);
    assert_eq!(shortcuts(&app).list, None, "the ten");
    assert_eq!(shortcuts(&app).selected, 5, "at the bookmark's list");
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    finish_waiting(&mut app);
    assert_eq!(menu(&app).side, Side::Right, "the menu back, read anew");
    assert!(app.shortcuts.drive_menu.is_none());
    for (code, modifiers) in [
        (KeyCode::Insert, KeyModifiers::NONE),
        (KeyCode::Char('n'), KeyModifiers::CONTROL),
    ] {
        app.show_drive_menu(Side::Right, places(), 1);
        press(&mut app, code, modifiers);
        assert_eq!(shortcuts(&app).selected, 0);
        assert!(app.shortcuts.drive_menu.is_some());
    }
    // A list chosen there goes on the active panel, the menu not back.
    app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(app.shortcuts.drive_menu.is_none());
}
