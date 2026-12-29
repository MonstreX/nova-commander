//! The menu bar's checks and a dialog waiting under its tree, drawn whole (split from `mod_tests`,
//! stage review R7L.14 finding 9: that file passed its size).

use super::tests::{app, press, render};
use super::*;
use ratatui::crossterm::event::KeyCode;

#[test]
fn the_menu_checks_the_view_or_the_info_panel_of_its_side() {
    let (_temp, mut app) = app(100, 30);
    app.execute(crate::app::Command::OpenMenu);
    let row_of = |text: &str, wanted: &str| -> String {
        text.lines()
            .find(|line| line.contains(wanted))
            .unwrap_or_default()
            .to_string()
    };
    let screen = render(&mut app, 100, 30);
    assert!(row_of(&screen, "Medium").contains('√'), "{screen}");
    app.overlay = None;
    app.execute(crate::app::Command::InfoPanel(crate::app::Side::Left));
    app.execute(crate::app::Command::OpenMenu);
    let screen = render(&mut app, 100, 30);
    assert!(row_of(&screen, "Info panel").contains('√'), "{screen}");
    assert!(!row_of(&screen, "Medium").contains('√'), "{screen}");
}

#[test]
fn the_copy_dialog_waits_under_its_tree() {
    use crate::app::tree_panel::{FolderTree, Purpose, TreePanel};
    let (temp, mut app) = app(100, 30);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::F(5));
    let Some(Overlay::Dialog(dialog)) = app.overlay.take() else {
        panic!("no copy dialog")
    };
    let tree = TreePanel::showing(crate::app::Side::Left, temp.path(), vec![]);
    let mut found = FolderTree::showing(tree, "");
    found.purpose = Purpose::Target(Box::new(dialog));
    app.overlay = Some(Overlay::FolderTree(Box::new(found)));
    let screen = render(&mut app, 100, 30);
    assert!(screen.contains(" Find folder "), "{screen}");
    let rows: Vec<&str> = screen.lines().collect();
    let prompt = rows.iter().find(|row| row.contains("Access rights:"));
    assert!(prompt.is_some(), "the dialog's left part shows: {screen}");
}

/// FAR's `AdjustTopPos`: a menu longer than the screen follows its cursor; the mouse finds its items there.
#[test]
fn a_menu_longer_than_the_screen_scrolls_to_its_cursor() {
    let (_temp, mut app) = app(80, 25);
    app.execute(crate::app::Command::OpenMenu);
    for _ in 0..3 {
        press(&mut app, KeyCode::Right);
    }
    let screen = render(&mut app, 80, 25);
    assert!(screen.contains("System settings"), "{screen}");
    assert!(!screen.contains("Check for updates"), "{screen}");
    press(&mut app, KeyCode::End);
    let screen = render(&mut app, 80, 25);
    assert!(screen.contains("Check for updates"), "{screen}");
    assert!(!screen.contains("System settings"), "{screen}");
    let area = app.mouse.menu.expect("the menu's place");
    assert_eq!(area.frame.y + area.frame.height, 25, "to the last row");
    assert!(area.first > 0, "scrolled");
    press(&mut app, KeyCode::Right);
    let screen = render(&mut app, 80, 25);
    assert!(
        screen.contains("Brief"),
        "the next menu from its first: {screen}"
    );
}
