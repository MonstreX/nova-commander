//! Values written into fields as LookDBF writes them.

use super::*;
use crate::table::Bit;
use crate::value;

fn field(kind: u8, len: usize, decimals: u8) -> Field {
    Field {
        name: b"F".to_vec(),
        kind,
        offset: 1,
        len,
        decimals,
        flags: 0,
        null: None,
        varying: None,
        descriptor: [0; 32],
    }
}

fn written(field: &Field, text: &str) -> Vec<u8> {
    let mut record = vec![b'#'; field.len + 1];
    set_field(
        field,
        &mut record,
        None,
        &Formats::default(),
        text.as_bytes(),
    );
    record[1..].to_vec()
}

#[test]
fn text_goes_left_and_numbers_right() {
    assert_eq!(written(&field(b'C', 6, 0), "ab"), b"ab    ");
    assert_eq!(written(&field(b'C', 3, 0), "abcdef"), b"abc");
    assert_eq!(written(&field(b'N', 8, 2), "12.5"), b"   12.50");
    assert_eq!(written(&field(b'N', 6, 0), " -7"), b"    -7");
    assert_eq!(written(&field(b'C', 4, 0), "   "), b"    ", "blanks: empty");
}

#[test]
fn binary_numbers_as_visual_foxpro_keeps_them() {
    assert_eq!(written(&field(b'I', 4, 0), "-2"), (-2i32).to_le_bytes());
    assert_eq!(written(&field(b'B', 8, 0), "1.5"), 1.5f64.to_le_bytes());
    assert_eq!(written(&field(b'Y', 8, 0), "3.25"), 32500i64.to_le_bytes());
    assert_eq!(written(&field(b'I', 4, 0), ""), [0; 4], "empty: zeros");
    assert_eq!(written(&field(b'0', 2, 0), "0AF"), [0x0a, 0xf0]);
}

#[test]
fn dates_in_the_users_format() {
    assert_eq!(written(&field(b'D', 8, 0), "03/12/2026"), b"20261203");
    assert_eq!(
        written(&field(b'D', 8, 0), "31/02/2026"),
        b"        ",
        "no such day"
    );
    assert_eq!(
        written(&field(b'D', 8, 0), " 3/12/2026"),
        b"        ",
        "not from the start"
    );
    let stamp = written(&field(b'T', 14, 0), "03/12/2026-10:20:30");
    assert_eq!(stamp, b"20261203102030");
    let binary = field(b'T', 8, 0);
    let bytes = written(&binary, "03/12/2026-10:20:30");
    let record: Vec<u8> = std::iter::once(b' ').chain(bytes).collect();
    let formats = Formats::default();
    let shown = value::shown(&binary, &record, None, &formats, true);
    assert_eq!(shown, b"03/12/2026-10:20:30");
}

#[test]
fn null_and_varying_flags() {
    let mut nullable = field(b'V', 4, 0);
    nullable.null = Some(Bit { byte: 0, mask: 1 });
    nullable.varying = Some(Bit { byte: 0, mask: 2 });
    let mut record = vec![b' ', b'x', b'x', b'x', b'x', 0];
    let flags = Some(5);
    assert!(set_null(&nullable, &mut record, flags));
    assert!(value::is_null(&nullable, &record, flags));
    let formats = Formats::default();
    set_field(&nullable, &mut record, flags, &formats, b"ab");
    assert!(!value::is_null(&nullable, &record, flags));
    assert!(value::is_short(&nullable, &record, flags));
    assert_eq!(&record[1..5], b"ab \x02", "its length in its last byte");
    set_field(&nullable, &mut record, flags, &formats, b"abcd");
    assert!(!value::is_short(&nullable, &record, flags));
    assert!(
        !set_null(&field(b'C', 2, 0), &mut record, flags),
        "not nullable"
    );
}

/// Review M6: a binary field of a length its kind does not have (a malformed header) takes what fits.
#[test]
fn a_binary_field_of_an_odd_length_takes_what_fits() {
    let formats = Formats::default();
    let mut record = vec![b' '; 9];
    let wide = field(b'I', 8, 0);
    set_field(&wide, &mut record, None, &formats, b"7");
    assert_eq!(&record[1..5], &7i32.to_le_bytes());
    let narrow = field(b'B', 2, 0);
    set_field(&narrow, &mut record, None, &formats, b"1");
    assert_eq!(&record[1..3], &1f64.to_le_bytes()[..2]);
}

/// Review M6: a currency field too wide or too narrow for its eight bytes takes what fits; the bytes
/// past its value and past its slot stay as they were.
#[test]
fn a_currency_field_of_an_odd_length_takes_what_fits() {
    let formats = Formats::default();
    let mut record = vec![b'#'; 12];
    let wide = field(b'Y', 10, 4);
    set_field(&wide, &mut record, None, &formats, b"2");
    assert_eq!(&record[1..9], &20_000i64.to_le_bytes());
    assert_eq!(&record[9..12], b"###", "past the value: as it was");
    let mut record = vec![b'#'; 6];
    let narrow = field(b'Y', 3, 4);
    set_field(&narrow, &mut record, None, &formats, b"1");
    assert_eq!(&record[1..4], &10_000i64.to_le_bytes()[..3]);
    assert_eq!(&record[4..6], b"##", "the next field untouched");
    let mut record = vec![b'#'; 8];
    let integer = field(b'I', 2, 0);
    set_field(&integer, &mut record, None, &formats, b"258");
    assert_eq!(&record[1..3], &258i32.to_le_bytes()[..2]);
    assert_eq!(&record[3..8], b"#####");
}
