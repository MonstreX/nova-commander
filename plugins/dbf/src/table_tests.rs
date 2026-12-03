//! A table's header, fields and records as LookDBF reads them.

use super::*;
use crate::fixture::{Spec, file, spec, table};

#[test]
fn the_fields_follow_one_another_and_the_records_are_read_by_number() {
    let bytes = table(
        0x03,
        &[spec("NAME", b'C', 6, 0), spec("SUM", b'N', 5, 2)],
        0,
        &[b"Alpha  1.25", b"*BetaX 2.50"],
    );
    let (_folder, path) = file("t.dbf", &bytes);
    let mut table = Table::open(&path).unwrap();
    assert_eq!(table.count, 2);
    let names: Vec<String> = table.fields.iter().map(Field::name_text).collect();
    assert_eq!(names, ["NAME", "SUM"]);
    assert_eq!((table.fields[1].offset, table.fields[1].len), (7, 5));
    assert_eq!(table.fields[1].decimals, 2);
    assert_eq!(table.record(1).unwrap(), b" Alpha  1.25");
    assert_eq!(table.record(2).unwrap()[0], DELETED);
    assert!(table.record(3).is_err());
    assert!(table.record(0).is_err());
    assert_eq!(table.header.language, 0x65);
    assert_eq!(table.extension, [0x0D]);
}

#[test]
fn a_long_character_field_takes_its_decimals_as_its_lengths_high_byte() {
    let bytes = table(0x03, &[spec("TEXT", b'C', 4, 1)], 0, &[b"x"]);
    let (header, fields, _) = parse(&bytes).unwrap();
    assert_eq!(fields[0].len, 260);
    assert_eq!(fields[0].decimals, 0);
    assert_eq!(header.record_len, 261);
}

#[test]
fn bytes_past_the_fields_are_dummy_fields_of_255_at_most() {
    let mut bytes = table(0x03, &[spec("A", b'C', 1, 0)], 0, &[]);
    bytes[10..12].copy_from_slice(&300u16.to_le_bytes());
    let (_, fields, _) = parse(&bytes).unwrap();
    let dummies: Vec<(String, usize, usize)> = (fields.iter().skip(1))
        .map(|f| (f.name_text(), f.offset, f.len))
        .collect();
    assert_eq!(
        dummies,
        [("#1#".to_string(), 2, 255), ("#2#".to_string(), 257, 43)]
    );
    assert!(fields[1..].iter().all(|f| f.kind == b'#'));
}

#[test]
fn a_visual_foxpro_table_keeps_its_backlink_and_reads_its_null_flags() {
    let fields = [
        Spec {
            flags: 0x02,
            ..spec("NOTE", b'V', 10, 0)
        },
        Spec {
            flags: 0x02,
            ..spec("WHEN", b'D', 8, 0)
        },
        Spec {
            flags: 0x05,
            ..spec("_NullFlags", b'0', 1, 0)
        },
    ];
    let bytes = table(0x30, &fields, 263, &[b"abc"]);
    let (_folder, path) = file("v.dbf", &bytes);
    let table = Table::open(&path).unwrap();
    assert_eq!(table.extension.len(), 264);
    assert_eq!(table.extension[0], 0x0D);
    let note = &table.fields[0];
    assert_eq!(note.varying, Some(Bit { byte: 0, mask: 1 }));
    assert_eq!(note.null, Some(Bit { byte: 0, mask: 2 }));
    assert_eq!(table.fields[1].null, Some(Bit { byte: 0, mask: 4 }));
    assert_eq!(table.null_flags, Some(1 + 10 + 8));
}

#[test]
fn null_bits_go_on_to_the_next_byte_after_eight() {
    let mut fields: Vec<Spec> = (0..9)
        .map(|_| Spec {
            flags: 0x02,
            ..spec("N", b'C', 1, 0)
        })
        .collect();
    fields.push(Spec {
        flags: 0x05,
        ..spec("_NULLFLAGS", b'0', 2, 0)
    });
    let (_, parsed, _) = parse(&table(0x30, &fields, 0, &[])).unwrap();
    assert_eq!(
        parsed[7].null,
        Some(Bit {
            byte: 0,
            mask: 0x80
        })
    );
    assert_eq!(parsed[8].null, Some(Bit { byte: 1, mask: 1 }));
}

#[test]
fn not_a_table_is_told() {
    assert!(parse(b"short").is_err());
    let mut no_end = table(0x03, &[spec("A", b'C', 1, 0)], 0, &[]);
    no_end[64] = b'X';
    assert!(parse(&no_end).is_err(), "no 0x0D before the records");
    let mut no_length = table(0x03, &[spec("A", b'C', 1, 0)], 0, &[]);
    no_length[10..12].copy_from_slice(&0u16.to_le_bytes());
    assert!(parse(&no_length).is_err());
    let mut too_long = table(0x03, &[spec("A", b'C', 9, 0)], 0, &[]);
    too_long[10..12].copy_from_slice(&5u16.to_le_bytes());
    assert!(parse(&too_long).is_err(), "fields longer than the record");
}

#[test]
fn a_file_cut_short_holds_fewer_records_than_its_header_says() {
    let mut bytes = table(0x03, &[spec("A", b'C', 3, 0)], 0, &[b"one", b"two"]);
    bytes.truncate(bytes.len() - 3);
    let (_folder, path) = file("cut.dbf", &bytes);
    let table = Table::open(&path).unwrap();
    assert_eq!((table.header.records, table.count), (2, 1));
}
