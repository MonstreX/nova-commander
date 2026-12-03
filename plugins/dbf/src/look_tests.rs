//! The table's window state: its columns, geometry and coding.

use super::*;
use crate::fixture::sample;

#[test]
fn a_table_opens_with_its_columns_and_records() {
    let (_dir, look) = sample(Options::default());
    assert_eq!(look.columns.shown.len(), 2);
    assert_eq!(look.columns.shown[0].width, 11);
    assert_eq!(look.records.len(), 3);
    assert_eq!(look.page(), 22);
    assert_eq!(look.lead(), 2);
    assert_eq!(look.room(), 78);
    assert_eq!(look.current_field().unwrap().name, b"NAME");
}

#[test]
fn record_numbers_take_their_room() {
    let options = Options {
        line_nums: true,
        ..Options::default()
    };
    let (_dir, mut look) = sample(options);
    assert_eq!(look.number_width(), 2);
    assert_eq!(look.lead(), 4);
    look.set_line_nums(false);
    assert_eq!(look.columns.room, 78);
}

#[test]
fn the_current_value_is_read_in_the_coding_shown() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(look.current_value().as_deref(), Some("Ivanov    "));
    look.records.down(2);
    let cyrillic: String = (0..=255u8)
        .map(|b| match b {
            0xc0 => 'А',
            0xe1 => 'б',
            0xe2 => 'в',
            b => char::from(b),
        })
        .collect();
    look.chars = chars_of(Some(&cyrillic));
    assert_eq!(look.current_value().as_deref(), Some("Абв       "));
    look.columns.right();
    assert_eq!(look.current_value().as_deref(), Some("  333.25"));
}

#[test]
fn codings_are_named_as_lookdbf_names_them() {
    let win = Coding {
        dos: false,
        table: None,
    };
    assert_eq!((win.label(), win.other()), ("Win", "DOS"));
    assert_eq!(win.page(), CodePage::Ansi);
    let alt = Coding {
        table: Some(1251),
        ..win
    };
    assert_eq!(alt.label(), "Alt");
    assert_eq!(alt.page(), CodePage::Number(1251));
    let dos = Coding { dos: true, ..alt };
    assert_eq!((dos.label(), dos.other()), ("DOS", "Alt"));
    assert_eq!(dos.page(), CodePage::Oem);
}

#[test]
fn a_code_pages_characters_and_their_control_ones() {
    let chars = chars_of(None);
    assert_eq!((chars[0x41], chars[0x0a], chars[0xe9]), ('A', ' ', 'é'));
    assert_eq!(chars_of(Some("short"))[0x41], 'A', "not 256: Latin-1");
    assert_eq!(digits(0), 1);
    assert_eq!(digits(12345), 5);
}

#[test]
fn the_command_lines_keys_and_file() {
    let (options, name) = Options::parse(" /d /N \"C:\\a b\\t.dbf\"");
    assert!(options.dos && options.line_nums && options.look_only);
    assert!(!options.full_memo);
    assert_eq!(name, "C:\\a b\\t.dbf");
    let (options, name) = Options::parse("/e/m t.dbf");
    assert!(!options.look_only && options.full_memo);
    assert_eq!(name, "t.dbf");
}

#[test]
fn a_new_size_moves_the_cursor_and_the_columns() {
    let (_dir, mut look) = sample(Options::default());
    look.records.down(2);
    look.resize(40, 4);
    assert_eq!(look.page(), 1);
    assert_eq!(look.records.row, 0);
    assert_eq!(look.columns.room, 38);
}
