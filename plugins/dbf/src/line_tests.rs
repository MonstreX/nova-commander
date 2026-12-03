//! The edit line over a cell.

use super::*;

#[test]
fn the_first_character_typed_replaces_the_value() {
    let mut line = EditLine::new("Ivanov", 10, None);
    assert!(line.unchanged);
    assert_eq!(line.key("x", Some('x')), LineKey::Changed);
    assert_eq!(line.value(), "x");
    assert!(!line.unchanged);
    line.key("y", Some('y'));
    assert_eq!(line.value(), "xy");
}

#[test]
fn arrows_keep_the_value_and_keys_edit_it() {
    let mut line = EditLine::new("abc", 4, None);
    line.key("End", None);
    assert_eq!(line.cursor, 3);
    line.key("d", Some('d'));
    assert_eq!(
        line.key("e", Some('e')),
        LineKey::Nothing,
        "the field is full"
    );
    line.key("Left", None);
    line.key("BS", None);
    assert_eq!(line.value(), "abd");
    line.key("Home", None);
    line.key("Del", None);
    assert_eq!(line.value(), "bd");
    line.key("Ctrl+Y", None);
    assert_eq!(line.value(), "");
    assert_eq!(line.key("Enter", None), LineKey::Accept);
    assert_eq!(line.key("Esc", None), LineKey::Cancel);
    assert_eq!(line.key("F9", None), LineKey::Nothing);
}

#[test]
fn a_dates_mask_takes_digits_and_keeps_its_separators() {
    let mut line = EditLine::new("", 10, Some("01/01/2000"));
    assert_eq!(line.value(), "  /  /    ");
    for ch in "03122026".chars() {
        line.key(&ch.to_string(), Some(ch));
    }
    assert_eq!(line.value(), "03/12/2026");
    let mut line = EditLine::new("03/12/2026", 10, Some("01/01/2000"));
    line.key("Right", None);
    line.key("Right", None);
    assert_eq!(line.cursor, 3, "over the separator");
    assert_eq!(line.key("x", Some('x')), LineKey::Nothing, "digits only");
    line.key("0", Some('0'));
    assert_eq!(line.value(), "03/02/2026");
    line.key("BS", None);
    assert_eq!(line.value(), "03/ 2/2026");
    line.key("End", None);
    line.key("Del", None);
    assert_eq!(line.value(), "03/ 2/202 ");
}

#[test]
fn a_long_value_scrolls_to_the_cursor() {
    let mut line = EditLine::new("abcdefghij", 20, None);
    line.key("End", None);
    assert_eq!(line.shown(4), ("hij".to_string(), 3));
    line.key("Home", None);
    assert_eq!(line.shown(4), ("abcd".to_string(), 0));
}
