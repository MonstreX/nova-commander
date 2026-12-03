//! LookDBF's editing keys in the window.

use crate::fixture::sample;
use crate::keys::{Act, Ask, Problem};
use crate::look::Options;

#[test]
fn enter_edits_the_cell_and_its_value_is_written() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(look.key("Enter"), Act::Draw);
    let (x, y, text, cursor) = look.edit_shown().unwrap();
    assert_eq!((x, y, text.as_str(), cursor), (2, 2, "Ivanov", 2));
    assert_eq!(look.key_typed("P", Some('P')), Act::Draw);
    assert_eq!(look.key_typed("Enter", None), Act::Ask(Ask::Store));
    assert_eq!(look.store(b"Popov"), Act::Draw);
    assert!(look.edit.is_none());
    assert_eq!(look.current_value().as_deref(), Some("Popov     "));
    let lines = look.lines();
    assert!(lines[2].chars.iter().collect::<String>().contains("Popov"));
}

#[test]
fn the_edit_line_is_drawn_unchanged_then_in_its_colour() {
    use crate::screen::role;
    let (_dir, mut look) = sample(Options::default());
    look.columns.right();
    look.key("Enter");
    let lines = look.lines();
    assert_eq!(lines[2].roles[13], role::EDIT_UNCHANGED);
    assert_eq!(look.cursor(), Some((13, 2)));
    look.key_typed("5", Some('5'));
    let lines = look.lines();
    assert_eq!(lines[2].roles[13], role::EDIT_TEXT);
    assert_eq!(look.key_typed("Esc", None), Act::Draw);
    assert!(look.edit.is_none() && look.cursor().is_none());
    assert_eq!(
        look.current_value().as_deref(),
        Some("    1.50"),
        "not written"
    );
}

#[test]
fn del_flags_the_record_and_ctrl_d_ctrl_i_the_marked_ones() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(look.key("Del"), Act::Draw);
    assert_eq!(look.record(1).unwrap()[0], b'*');
    look.key("Del");
    assert_eq!(look.record(1).unwrap()[0], b' ');
    assert_eq!(look.key("Ctrl+D"), Act::Ask(Ask::Problem(Problem::NoMarks)));
    look.key("Add");
    assert_eq!(look.key("Ctrl+D"), Act::Draw);
    assert!((1..=3).all(|n| look.record(n).unwrap()[0] == b'*'));
    look.key("Ctrl+I");
    assert!((1..=3).all(|n| look.record(n).unwrap()[0] == b' '));
}

#[test]
fn a_table_viewed_only_is_not_changed() {
    let options = Options {
        look_only: true,
        ..Options::default()
    };
    let (_dir, mut look) = sample(options);
    assert_eq!(look.key("Enter"), Act::Nothing);
    assert_eq!(look.key("Del"), Act::Ask(Ask::Problem(Problem::LookOnly)));
    assert_eq!(
        look.key("Ctrl+D"),
        Act::Ask(Ask::Problem(Problem::LookOnly))
    );
    assert_eq!(look.key("Ctrl+Del"), Act::Nothing);
    assert_eq!(
        look.key("Shift+F2"),
        Act::Ask(Ask::Problem(Problem::LookOnly))
    );
    assert_eq!(
        look.key("Ctrl+F2"),
        Act::Ask(Ask::Problem(Problem::LookOnly))
    );
    assert_eq!(look.record(2).unwrap()[0], b'*', "unchanged");
}

#[test]
fn keys_for_the_programs_dialogs() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(look.key("F4"), Act::Ask(Ask::Record));
    assert_eq!(look.key("Shift+F2"), Act::Ask(Ask::Header));
    assert_eq!(look.key("Ctrl+F2"), Act::Ask(Ask::Pack));
    assert_eq!(look.key("Ctrl+Del"), Act::Nothing, "not nullable");
    assert_eq!(sample_mask(), "01/01/2000");
}

fn sample_mask() -> String {
    sample_of(&crate::value::Formats::default().date)
}

fn sample_of(format: &crate::dates::DateFormat) -> String {
    super::sample(format)
}
