//! The table's window as it is drawn: the rows' text and colours.

use super::*;
use crate::fixture::sample;
use crate::look::Options;

fn text(line: &Line) -> String {
    line.chars.iter().collect::<String>().trim_end().to_string()
}

#[test]
fn the_records_rows_show_their_fields_between_separators() {
    let (_dir, mut look) = sample(Options::default());
    let lines = look.lines();
    assert_eq!(lines.len(), 25);
    assert_eq!(text(&lines[1]), "*│ NAME     │ SUM    │");
    assert_eq!(text(&lines[2]), " │Ivanov    │    1.50│");
    assert_eq!(text(&lines[3]), "*│Petrov    │   22.00│", "deleted");
    assert_eq!(text(&lines[5]), "", "no record");
    assert_eq!(lines[2].roles[0], role::CURRENT_RECORD);
    assert_eq!(lines[2].roles[2], role::CURRENT_FIELD);
    assert_eq!(lines[2].roles[12], role::CURRENT_RECORD, "the separator");
    assert_eq!(lines[3].roles[2], role::TEXT);
}

#[test]
fn record_numbers_lead_the_rows() {
    let options = Options {
        line_nums: true,
        ..Options::default()
    };
    let (_dir, mut look) = sample(options);
    let lines = look.lines();
    assert_eq!(text(&lines[1]), "***│ NAME     │ SUM    │");
    assert_eq!(text(&lines[3]), " 2*│Petrov    │   22.00│");
}

#[test]
fn the_status_line_tells_the_file_coding_marks_column_and_record() {
    let (_dir, mut look) = sample(Options::default());
    look.name = "people.dbf".to_string();
    look.records.set_mark(2, true);
    look.records.down(1);
    look.columns.hide();
    let status = text(&look.lines()[0]);
    assert!(status.starts_with(" people.dbf Win 11 "), "{status:?}");
    assert!(status.ends_with("2/2 2/3"), "{status:?}");
    assert!(status.contains("A!<>"), "{status:?}");
    let line = &look.lines()[0];
    assert_eq!(line.roles[12], role::CODE_PAGE);
    assert_eq!(line.roles[16], role::MARKED_COUNT);
    assert_eq!(line.roles[17], role::HIDDEN_COUNT);
    assert_eq!(line.roles[78], role::RECORD_NUMBERS);
}

#[test]
fn marked_rows_and_the_marked_cursor_have_their_colours() {
    let (_dir, mut look) = sample(Options::default());
    look.records.set_mark(1, true);
    look.records.set_mark(2, true);
    let lines = look.lines();
    assert_eq!(lines[2].roles[0], role::MARKED_CURRENT_RECORD);
    assert_eq!(lines[2].roles[3], role::MARKED_CURRENT_FIELD);
    assert_eq!(lines[3].roles[0], role::MARKED);
    let keys = text(&lines[24]);
    assert!(keys.contains(" 5Select"), "{keys:?}");
}

#[test]
fn the_key_bar_names_the_keys() {
    let (_dir, mut look) = sample(Options::default());
    let keys = look.lines()[24].clone();
    assert_eq!(
        text(&keys),
        " 1Help   2Info   3More   4Edit   5       6Sum    7Search 8DOS    9Export10Exit"
    );
    assert_eq!(keys.roles[0], role::KEY_NUMBERS);
    assert_eq!(keys.roles[2], role::KEY_NAMES);
}

#[test]
fn a_column_scrolled_shows_arrows_in_its_name() {
    let (_dir, mut look) = sample(Options::default());
    look.columns.shown[0].width = 6;
    look.columns.shown[0].pos = 2;
    let lines = look.lines();
    assert_eq!(text(&lines[1]), "*│←NAM→│ SUM    │");
    assert_eq!(text(&lines[2]), " │anov │    1.50│");
}

#[test]
fn a_long_search_and_name_are_cut() {
    let (_dir, mut look) = sample(Options::default());
    look.name = format!("C:\\{}\\people.dbf", "folder".repeat(20));
    look.find.sample.text = "x".repeat(100);
    let status = text(&look.lines()[0]);
    assert!(status.starts_with(" ...erfolder"), "{status:?}");
    assert!(status.contains("people.dbf Win"), "{status:?}");
    assert!(status.contains("xx..."), "{status:?}");
    assert_eq!(cut_left("abc", 5), "abc");
}

#[test]
fn the_window_is_drawn_into_its_frame() {
    use nc_plugin_sdk::api::{self, NcCell};
    let (_dir, mut look) = sample(Options::default());
    let mut cells = vec![NcCell::BLANK; 80 * 25];
    look.draw(&mut Frame::new(80, 25, &mut cells));
    let cell = cells[2 * 80 + 2];
    assert_eq!(char::from_u32(cell.ch), Some('I'));
    assert_eq!(cell.fg, api::COLOR_ROLE | role::CURRENT_FIELD as u32);
}
