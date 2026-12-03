//! The texts of F2, F6, Alt+F8 and Shift+Ins.

use super::*;
use crate::fixture::sample;
use crate::look::Options;

#[test]
fn f2_tells_the_tables_kind_lengths_and_fields() {
    let (_dir, look) = sample(Options::default());
    let lines = info_lines(&look);
    assert_eq!(lines[0], "File type        dBase III+  03h");
    assert!(lines[2].ends_with("   No"), "{:?}", lines[2]);
    assert!(lines[5].ends_with("    2"), "{:?}", lines[5]);
    let fields = field_lines(&look);
    assert_eq!(fields.len(), 2);
    assert!(fields[1].starts_with("SUM         N"), "{:?}", fields[1]);
    assert_eq!(kind_name(0x99), "<Unknown>");
}

#[test]
fn f6_sums_the_marked_records_numbers() {
    let (_dir, mut look) = sample(Options::default());
    assert_eq!(sum_lines(&mut look), Err(NoSum::NoMarks));
    look.records.set_mark(1, true);
    look.records.set_mark(3, true);
    let lines = sum_lines(&mut look).unwrap();
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("SUM"), "{:?}", lines[0]);
    assert!(lines[0].ends_with("334.75"), "{:?}", lines[0]);
    look.columns.current = 1;
    look.columns.hide();
    assert_eq!(sum_lines(&mut look), Err(NoSum::NoNumbers), "hidden");
}

#[test]
fn alt_f8_goes_to_a_number_or_by_one() {
    assert_eq!(go_to_target("7", 1, 10), Some(7));
    assert_eq!(go_to_target("11", 1, 10), None);
    assert_eq!(go_to_target("0", 1, 10), None);
    assert_eq!(go_to_target("+3", 5, 10), Some(8));
    assert_eq!(go_to_target("+30", 5, 10), Some(10));
    assert_eq!(go_to_target("-30", 5, 10), Some(1));
    assert_eq!(go_to_target("x", 5, 10), None);
}

#[test]
fn shift_ins_lists_the_hidden_columns_the_latest_first() {
    let (_dir, mut look) = sample(Options::default());
    let extra = look.columns.shown[1].clone();
    look.columns.hide();
    look.columns.hidden.push(extra);
    assert_eq!(hidden_names(&look), ["SUM", "NAME"]);
    assert_eq!(memo_title("NOTES", 3, 17), "NOTES─3─17");
}
