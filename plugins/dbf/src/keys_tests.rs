//! LookDBF's keys and mouse in the table's window.

use nc_plugin_sdk::{MouseAction, MouseEvent};

use super::*;
use crate::fixture::sample;
use crate::look::Options;

fn press(x: u16, y: u16, action: MouseAction, right: bool) -> MouseEvent {
    MouseEvent {
        x,
        y,
        left: !right,
        right,
        middle: false,
        action,
        shift: false,
        ctrl: false,
        alt: false,
    }
}

#[test]
fn arrows_and_pages_move_over_records_and_columns() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(look.key("Up"), Act::Nothing);
    assert_eq!(look.key("Down"), Act::Draw);
    assert_eq!(look.key("Ctrl+PgDn"), Act::Draw);
    assert_eq!(look.records.current(), Some(3));
    assert_eq!(look.key("PgUp"), Act::Draw);
    assert_eq!(look.records.current(), Some(1));
    assert_eq!(look.key("Right"), Act::Draw);
    assert_eq!(look.key("Right"), Act::Nothing);
    assert_eq!(look.key("Home"), Act::Draw);
    assert_eq!(look.key("Ctrl+End"), Act::Draw);
    assert_eq!((look.records.current(), look.columns.current), (Some(3), 1));
    assert_eq!(look.key("Ctrl+Home"), Act::Draw);
    assert_eq!((look.records.current(), look.columns.current), (Some(1), 0));
}

#[test]
fn tab_goes_on_to_the_next_records_first_column() {
    let (_dir, mut look) = sample(Options::default());
    look.key("Tab");
    assert_eq!(look.columns.current, 1);
    look.key("Tab");
    assert_eq!((look.records.current(), look.columns.current), (Some(2), 0));
    look.key("Shift+Tab");
    assert_eq!((look.records.current(), look.columns.current), (Some(1), 1));
    look.key("Home");
    assert_eq!(
        look.key("Shift+Tab"),
        Act::Nothing,
        "the first record's first field"
    );
}

#[test]
fn marks_with_ins_shift_arrows_and_grey_keys() {
    let (_dir, mut look) = sample(Options::default());
    look.key("Ins");
    assert!(look.records.is_marked(1));
    assert_eq!(look.records.current(), Some(2), "and down");
    look.key("Shift+Down");
    assert_eq!(look.records.marked(), 2);
    look.key("Subtract");
    assert_eq!(look.records.marked(), 0);
    look.key("Add");
    assert_eq!(look.records.marked(), 3);
    look.key("Multiply");
    assert_eq!(look.records.marked(), 0);
    look.key("Ctrl+PgUp");
    look.key("Ctrl+Multiply");
    assert_eq!(look.records.marked(), 1, "the deleted one");
    assert!(look.records.is_marked(2));
    assert_eq!(look.key("Ctrl+Down"), Act::Draw);
    assert_eq!(look.records.current(), Some(2));
    assert_eq!(look.key("F5"), Act::Draw);
    assert!(look.records.marked_only());
    look.key("Space");
    assert!(!look.records.marked_only(), "the last mark gone: all again");
}

#[test]
fn column_keys_hide_show_move_and_size() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(look.key("Shift+Ins"), Act::Nothing, "none hidden");
    assert_eq!(look.key("Ctrl+Right"), Act::Draw);
    assert_eq!(look.columns.shown[1].field, 0);
    look.key("Shift+Del");
    assert_eq!(
        look.key("Shift+Ins"),
        Act::Draw,
        "one hidden: shown at once"
    );
    look.key("Shift+Del");
    look.columns.current = 0;
    assert_eq!(look.key("Shift+Del"), Act::Nothing, "the last one stays");
    let extra = look.columns.shown[0].clone();
    look.columns.hidden.push(extra);
    assert_eq!(
        look.key("Shift+Ins"),
        Act::Ask(Ask::ShowColumn),
        "two hidden"
    );
    assert_eq!(look.key("Shift+Left"), Act::Draw);
    assert_eq!(look.key("Alt+Home"), Act::Draw, "a narrowed number's start");
    assert_eq!(look.key("Alt+Home"), Act::Nothing);
}

#[test]
fn keys_for_the_program() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(look.key("Esc"), Act::Close);
    assert_eq!(look.key("F10"), Act::Close);
    assert_eq!(look.key("F2"), Act::Ask(Ask::Info));
    assert_eq!(look.key("F6"), Act::Ask(Ask::Sum));
    assert_eq!(look.key("F8"), Act::Ask(Ask::Coding));
    assert_eq!(look.key("Alt+F8"), Act::Ask(Ask::GoTo));
    assert_eq!(look.key("Ctrl+C"), Act::Ask(Ask::Copy));
    assert_eq!(look.key("Shift+Enter"), Act::Ask(Ask::Rename));
    assert!(!look.on_memo());
    assert_eq!(look.key("F5"), Act::Nothing, "no marks");
}

#[test]
fn keys_for_the_search_and_the_export() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(look.key("F3"), Act::Ask(Ask::Next), "not a memo: search on");
    assert_eq!(look.key("Shift+F7"), Act::Ask(Ask::Next));
    assert_eq!(look.key("F7"), Act::Ask(Ask::Search));
    assert_eq!(look.key("Ctrl+F"), Act::Ask(Ask::Search));
    assert_eq!(look.key("Alt+F7"), Act::Ask(Ask::Conditions));
    assert_eq!(look.key("Ctrl+F7"), Act::Ask(Ask::Replace));
    assert_eq!(look.key("F9"), Act::Ask(Ask::Export));
    assert_eq!(look.key("Shift+F9"), Act::Ask(Ask::Import));
}

#[test]
fn keys_for_the_settings_and_the_templates() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(look.key("F1"), Act::Ask(Ask::Help));
    assert_eq!(look.key("Alt+F1"), Act::Ask(Ask::Configure));
    assert_eq!(look.key("Shift+F8"), Act::Ask(Ask::Table));
    assert_eq!(look.key("Shift+F6"), Act::Ask(Ask::SaveTemplate));
    let release = |delete| Act::Ask(Ask::Release { delete });
    assert_eq!(look.key("Ctrl+F6"), release(true));
    assert_eq!(look.key("Alt+F6"), release(false));
    assert_eq!(look.key("Shift+F10"), Act::Ask(Ask::SaveAndClose));
}

#[test]
fn the_mouse_picks_cells_marks_and_scrolls() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(
        look.mouse(&press(15, 4, MouseAction::Press, false)),
        Act::Draw
    );
    assert_eq!((look.records.current(), look.columns.current), (Some(3), 1));
    look.mouse(&press(3, 9, MouseAction::Press, true));
    assert!(
        look.records.is_marked(3),
        "below the last record: the last one"
    );
    assert_eq!(
        look.mouse(&press(40, 1, MouseAction::Press, false)),
        Act::Draw
    );
    assert_eq!(look.columns.current, 1);
    look.mouse(&press(3, 1, MouseAction::Press, false));
    assert_eq!(look.columns.current, 0);
    assert_eq!(
        look.mouse(&press(76, 0, MouseAction::Press, false)),
        Act::Draw
    );
    assert_eq!(look.records.current(), Some(1));
    look.mouse(&press(79, 0, MouseAction::Press, false));
    assert_eq!(look.records.current(), Some(3));
    assert_eq!(
        look.mouse(&press(0, 0, MouseAction::Wheel(1), false)),
        Act::Draw
    );
    assert_eq!(look.records.row, 0);
}

#[test]
fn the_key_bar_clicks_its_keys() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(
        look.mouse(&press(76, 24, MouseAction::Press, false)),
        Act::Close
    );
    assert_eq!(
        look.mouse(&press(9, 24, MouseAction::Press, false)),
        Act::Ask(Ask::Info)
    );
}
