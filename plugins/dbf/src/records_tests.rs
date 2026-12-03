//! Moving over the records as LookDBF does, with the marks and F5's marked only.

use super::*;

#[test]
fn down_goes_to_the_bottom_row_then_turns_the_page() {
    let mut records = Records::new(10, 4);
    assert!(records.down(1));
    assert_eq!((records.top, records.row), (0, 1));
    assert!(
        records.down(4),
        "a page from the second row: the bottom row, the page on"
    );
    assert_eq!((records.top, records.row), (4, 3));
    assert!(records.down(4));
    assert_eq!((records.top, records.row), (6, 3), "the last page full");
    assert!(!records.down(1), "the last record");
    assert_eq!(records.current(), Some(10));
    assert_eq!(records.shown(), [7, 8, 9, 10]);
}

#[test]
fn up_goes_to_the_top_row_and_turns_the_page() {
    let mut records = Records::new(10, 4);
    records.top = 6;
    records.row = 2;
    assert!(records.up(1));
    assert_eq!((records.top, records.row), (6, 1));
    assert!(records.up(4), "a page from the second row");
    assert_eq!((records.top, records.row), (2, 0));
    assert!(records.up(4));
    assert_eq!((records.top, records.row), (0, 0));
    assert!(!records.up(1));
}

#[test]
fn a_short_table_moves_the_cursor_only() {
    let mut records = Records::new(3, 10);
    assert!(records.down(10));
    assert_eq!((records.top, records.row), (0, 2));
    assert!(!records.down(1));
    assert!(records.to_first());
    assert!(records.to_last());
    assert_eq!(records.current(), Some(3));
    assert!(Records::new(0, 5).is_empty());
}

#[test]
fn the_first_and_the_last_record() {
    let mut records = Records::new(100, 10);
    assert!(records.to_last());
    assert_eq!(
        (records.top, records.row, records.current()),
        (90, 9, Some(100))
    );
    assert!(!records.to_last());
    assert!(records.to_first());
    assert_eq!(records.current(), Some(1));
}

#[test]
fn go_to_puts_a_record_on_screen() {
    let mut records = Records::new(100, 10);
    assert!(records.go_to(5));
    assert_eq!((records.top, records.row), (0, 4), "on screen: its row");
    assert!(records.go_to(50));
    assert_eq!((records.top, records.row), (49, 0), "else at the top");
    assert!(!records.go_to(101));
}

#[test]
fn marks_count_and_f5_shows_the_marked_ones_only() {
    let mut records = Records::new(10, 3);
    for number in [2, 5, 7, 9] {
        records.set_mark(number, true);
    }
    records.set_mark(5, true);
    assert_eq!(records.marked(), 4);
    assert!(records.toggle_marked_only());
    assert_eq!(records.shown(), [2, 5, 7]);
    assert!(records.down(3));
    assert_eq!(records.current(), Some(9));
    records.set_mark(9, false);
    records.marks_changed();
    assert_eq!(records.current(), Some(7), "the nearest left");
    records.mark_all(MarkAll::Clear);
    records.marks_changed();
    assert!(!records.marked_only(), "no marks: all again");
    assert_eq!(records.len(), 10);
    assert!(!records.toggle_marked_only(), "nothing marked");
}

#[test]
fn grey_keys_mark_every_record() {
    let mut records = Records::new(5, 3);
    records.set_mark(1, true);
    records.mark_all(MarkAll::Invert);
    assert_eq!(records.marked(), 4);
    assert!(!records.is_marked(1));
    records.mark_all(MarkAll::Set);
    assert_eq!(records.marked(), 5);
    records.set_mark(0, true);
    assert_eq!(records.marked(), 5, "no record 0");
}

#[test]
fn ctrl_arrows_go_from_mark_to_mark() {
    let mut records = Records::new(50, 5);
    records.set_mark(3, true);
    records.set_mark(40, true);
    assert!(records.next_marked());
    assert_eq!(records.current(), Some(3));
    assert!(records.next_marked());
    assert_eq!((records.current(), records.row), (Some(40), 0));
    assert!(!records.next_marked());
    assert!(records.previous_marked());
    assert_eq!(records.current(), Some(3));
    assert!(!records.previous_marked());
}

#[test]
fn a_new_size_keeps_the_cursor_on_screen() {
    let mut records = Records::new(50, 10);
    records.row = 9;
    records.resize(4);
    assert_eq!(records.row, 3);
    records.grow(51);
    assert!(records.go_to(51));
}
