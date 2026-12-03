//! Columns as LookDBF moves, hides, shows, narrows, widens and scrolls them.

use super::*;

fn columns(widths: &[usize], room: usize) -> Columns {
    let fields: Vec<(Vec<u8>, usize, bool)> = (widths.iter().enumerate())
        .map(|(n, &w)| (format!("F{n}").into_bytes(), w, n == 0))
        .collect();
    Columns::new(&fields, room)
}

#[test]
fn a_column_is_as_wide_as_its_value_or_its_name() {
    let fields = vec![
        (b"LONGNAME".to_vec(), 2, false),
        (b"A".to_vec(), 9, false),
        (b"B".to_vec(), 500, false),
    ];
    let columns = Columns::new(&fields, 78);
    let widths: Vec<usize> = columns.shown.iter().map(|c| c.width).collect();
    assert_eq!(widths, [10, 10, 78]);
}

#[test]
fn right_scrolls_the_screen_to_keep_the_current_column_whole() {
    let mut columns = columns(&[9, 9, 9, 9], 25);
    assert_eq!(columns.on_screen(), [(0, 0), (1, 10), (2, 20)]);
    assert!(columns.right());
    assert_eq!((columns.current, columns.first), (1, 0));
    assert!(columns.right());
    assert_eq!((columns.current, columns.first), (2, 1));
    assert_eq!(columns.x(), 10);
    assert!(columns.right());
    assert!(!columns.right());
    assert!(columns.left());
    assert!(columns.home());
    assert_eq!((columns.current, columns.first), (0, 0));
    assert!(columns.end());
    assert_eq!((columns.current, columns.first), (3, 2));
}

#[test]
fn a_hidden_column_comes_back_before_the_current_one() {
    let mut columns = columns(&[3, 3, 3], 80);
    columns.current = 1;
    assert!(columns.hide());
    assert_eq!(columns.hidden[0].field, 1);
    assert_eq!(columns.current().unwrap().field, 2);
    columns.current = 0;
    assert!(columns.show(0));
    let order: Vec<usize> = columns.shown.iter().map(|c| c.field).collect();
    assert_eq!(order, [1, 0, 2]);
    assert_eq!(columns.current().unwrap().field, 1);
    assert!(!columns.show(0), "none hidden");
    columns.hide();
    columns.hide();
    assert!(!columns.hide(), "never the last one shown");
}

#[test]
fn ctrl_arrows_move_the_column() {
    let mut columns = columns(&[3, 3, 3], 80);
    assert!(!columns.shift(false));
    assert!(columns.shift(true));
    let order: Vec<usize> = columns.shown.iter().map(|c| c.field).collect();
    assert_eq!((order, columns.current), (vec![1, 0, 2], 1));
}

#[test]
fn a_narrowed_number_shows_its_right_end_and_a_value_scrolls() {
    let mut columns = columns(&[5, 5], 80);
    assert_eq!(columns.shown[0].width, 6);
    assert!(columns.narrow());
    assert_eq!(columns.shown[0].pos, 1, "a number");
    assert!(columns.widen());
    assert_eq!((columns.shown[0].width, columns.shown[0].pos), (6, 0));
    columns.current = 1;
    columns.narrow();
    columns.narrow();
    assert_eq!(columns.shown[1].pos, 0, "text keeps its start");
    assert!(columns.scroll(Scroll::Right));
    assert!(columns.scroll(Scroll::End));
    assert_eq!(columns.shown[1].pos, 2);
    assert!(!columns.scroll(Scroll::Right));
    assert!(columns.scroll(Scroll::Home));
    assert!(!columns.scroll(Scroll::Left));
    columns.shown[1].width = 2;
    assert!(!columns.narrow(), "two at least");
}

#[test]
fn f2_goes_to_a_field_hidden_or_not() {
    let mut columns = columns(&[9, 9, 9, 9], 25);
    assert!(columns.go_to_field(3));
    assert_eq!((columns.current, columns.first), (3, 2));
    assert!(!columns.go_to_field(3));
    columns.current = 1;
    columns.first = 1;
    columns.hide();
    assert!(columns.go_to_field(1));
    assert_eq!(columns.current().unwrap().field, 1);
}

#[test]
fn a_click_finds_its_column() {
    let mut columns = columns(&[9, 9, 9], 25);
    assert_eq!(columns.at_x(0), Some(0));
    assert_eq!(columns.at_x(12), Some(1));
    assert_eq!(columns.at_x(24), Some(2));
    assert!(columns.set_current(1));
    assert!(!columns.set_current(1));
    columns.rename(b"A very long name, longer than allowed".to_vec());
    assert_eq!(columns.current().unwrap().name.len(), NAME_MAX);
}
