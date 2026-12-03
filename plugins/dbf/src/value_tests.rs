//! Each kind of field shown as LookDBF shows it, its column's width, its kind's line and sums.

use super::*;
use crate::table::Bit;

fn field(kind: u8, offset: usize, len: usize, decimals: u8) -> Field {
    Field {
        name: b"F".to_vec(),
        kind,
        offset,
        len,
        decimals,
        flags: 0,
        null: None,
        varying: None,
        descriptor: [0; 32],
    }
}

fn show(field: &Field, record: &[u8]) -> String {
    String::from_utf8(shown(field, record, None, &Formats::default(), true)).unwrap()
}

#[test]
fn text_and_numbers_are_their_characters() {
    assert_eq!(show(&field(b'C', 1, 5, 0), b" ab\0cd"), "ab cd");
    assert_eq!(show(&field(b'N', 1, 6, 2), b"   1.50"), "  1.50");
    assert_eq!(show(&field(b'L', 1, 1, 0), b" T"), "T");
}

#[test]
fn binary_numbers_are_written_as_lookdbf_writes_them() {
    let mut record = vec![b' '];
    record.extend_from_slice(&(-42i32).to_le_bytes());
    assert_eq!(show(&field(b'I', 1, 4, 0), &record), "        -42");
    let mut record = vec![b' '];
    record.extend_from_slice(&1_234_500i64.to_le_bytes());
    assert_eq!(
        show(&field(b'Y', 1, 8, 4), &record),
        format!("{:>21}", "123.4500")
    );
    let mut record = vec![b' '];
    record.extend_from_slice(&2.5f64.to_le_bytes());
    assert_eq!(
        show(&field(b'B', 1, 8, 0), &record),
        format!("{:>21}", "2.5")
    );
}

#[test]
fn dates_are_shown_in_the_users_formats() {
    assert_eq!(show(&field(b'D', 1, 8, 0), b" 20261203"), "03/12/2026");
    assert_eq!(show(&field(b'D', 1, 8, 0), b"         "), "  /  /    ");
    let (day, millis) = dates::to_julian(&dates::Stamp {
        year: 2026,
        month: 12,
        day: 3,
        hour: 10,
        minute: 20,
        second: 30,
        milli: 0,
    });
    let mut record = vec![b' '];
    record.extend_from_slice(&day.to_le_bytes());
    record.extend_from_slice(&millis.to_le_bytes());
    assert_eq!(show(&field(b'T', 1, 8, 0), &record), "03/12/2026-10:20:30");
    assert_eq!(
        show(&field(b'T', 1, 14, 0), b" 20261203102030"),
        "03/12/2026-10:20:30"
    );
}

#[test]
fn memos_and_objects_are_markers() {
    assert_eq!(show(&field(b'M', 1, 10, 0), b"         3"), "Memo");
    assert_eq!(show(&field(b'M', 1, 10, 0), b"           "), "");
    assert_eq!(show(&field(b'G', 1, 4, 0), b"     "), "Gnrl");
    assert_eq!(show(&field(b'P', 1, 4, 0), b"     "), "Pict");
    assert_eq!(show(&field(b'0', 1, 2, 0), b" \x0a\xff"), "0AFF");
}

#[test]
fn a_null_and_a_short_varchar_are_read_by_the_null_flags() {
    let mut note = field(b'V', 1, 5, 0);
    note.varying = Some(Bit { byte: 0, mask: 1 });
    note.null = Some(Bit { byte: 0, mask: 2 });
    let formats = Formats::default();
    let record = b" abc\x00\x03\x01";
    let text = shown(&note, record, Some(6), &formats, true);
    assert_eq!(text, b"abc");
    let record = b" abc\x00\x03\x03";
    assert_eq!(shown(&note, record, Some(6), &formats, true), b"Null");
    assert_eq!(shown(&note, record, Some(6), &formats, false), b"abc");
    assert_eq!(width(&field(b'L', 1, 1, 0), &formats), 1);
    let mut logical = field(b'L', 1, 1, 0);
    logical.null = Some(Bit { byte: 0, mask: 4 });
    assert_eq!(width(&logical, &formats), 4, "room for Null");
}

#[test]
fn an_edit_line_loses_the_padding() {
    let formats = Formats::default();
    assert_eq!(
        for_edit(&field(b'C', 1, 6, 0), b" ab   ", None, &formats),
        b"ab"
    );
    assert_eq!(
        for_edit(&field(b'N', 1, 6, 2), b"  1.50", None, &formats),
        b"1.50"
    );
    assert_eq!(
        for_edit(&field(b'D', 1, 8, 0), b" 20261203", None, &formats),
        b"03/12/2026"
    );
}

#[test]
fn widths_and_kind_lines_are_lookdbfs() {
    let formats = Formats::default();
    let widths: Vec<usize> = [
        (b'D', 8),
        (b'T', 8),
        (b'M', 10),
        (b'0', 3),
        (b'I', 4),
        (b'Y', 8),
        (b'C', 7),
    ]
    .iter()
    .map(|&(kind, len)| width(&field(kind, 1, len, 0), &formats))
    .collect();
    assert_eq!(widths, [10, 19, 4, 6, 11, 21, 7]);
    assert_eq!(kind_line(&field(b'C', 1, 300, 0)), "C  300  Character");
    assert_eq!(kind_line(&field(b'N', 1, 8, 2)), "N  8.2  Number");
    let mut nullable = field(b'D', 1, 8, 0);
    nullable.null = Some(Bit { byte: 0, mask: 1 });
    assert_eq!(kind_line(&nullable), "D  8.0  Date Null");
    assert_eq!(kind_line(&field(b'Z', 1, 1, 0)), "Z  1.0  Unknown");
}

#[test]
fn sums_add_each_kind_its_way() {
    let number = field(b'N', 1, 6, 2);
    let mut sum = zero(&number);
    for record in [b"   1.50", b"  -0.25", b"       "] {
        sum = add(sum, &number, record.as_slice());
    }
    assert_eq!(sum, Sum::Scaled(125));
    assert_eq!(sum_text(sum, &number), format!("{:>21}", "1.25"));
    let wide = field(b'N', 1, 25, 3);
    let sum = add(zero(&wide), &wide, format!(" {:>25}", "2.125").as_bytes());
    assert_eq!(sum_text(sum, &wide), format!("{:>21}", "2.125"));
    let integer = field(b'I', 1, 4, 0);
    let mut record = vec![b' '];
    record.extend_from_slice(&7i32.to_le_bytes());
    let sum = add(add(zero(&integer), &integer, &record), &integer, &record);
    assert_eq!(sum_text(sum, &integer), format!("{:>21}", "14"));
    let text = field(b'C', 1, 2, 0);
    assert_eq!(
        add(zero(&text), &text, b" 12"),
        Sum::Scaled(0),
        "not a number"
    );
}
