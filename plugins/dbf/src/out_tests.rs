//! The DBF export and the import.

use super::*;
use crate::fixture::sample;
use crate::look::Options;

fn same(text: &str) -> Vec<u8> {
    text.bytes().collect()
}

#[test]
fn the_dbf_holds_the_shown_fields_and_the_records() {
    let (dir, mut look) = sample(Options::default());
    look.columns.shift(true);
    look.columns.current = 0;
    look.columns.rename(b"WHO".to_vec());
    let export = Export::new("x", 3);
    let path = dir.path().join("out.dbf");
    assert_eq!(look.write_dbf(&path, &export, &[3, 1], &same).unwrap(), 2);
    let mut written = Table::open(&path).unwrap();
    assert_eq!(written.count, 2);
    let names: Vec<String> = written.fields.iter().map(Field::name_text).collect();
    assert_eq!(names, ["WHO", "NAME"], "in the shown order, as renamed");
    assert_eq!(written.header.kind, 3);
    let first = written.record(1).unwrap();
    assert_eq!(first, b"   333.25\xc0\xe1\xe2       ");
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes.last(), Some(&0x1a));
    let empty = Export {
        empty: true,
        file_type: true,
        kind: "83".to_string(),
        ..export
    };
    assert_eq!(look.write_dbf(&path, &empty, &[1], &same).unwrap(), 0);
    let written = Table::open(&path).unwrap();
    assert_eq!((written.count, written.header.kind), (0, 0x83));
}

#[test]
fn import_appends_the_matching_fields() {
    let (dir, mut look) = sample(Options::default());
    let path = dir.path().join("copy.dbf");
    let export = Export {
        actual: false,
        ..Export::new("x", 3)
    };
    look.write_dbf(&path, &export, &[1, 2], &same).unwrap();
    assert_eq!(look.import(&path).unwrap(), 2);
    assert_eq!(look.table.count, 5);
    assert_eq!(look.current_record(), Some(4));
    assert_eq!(look.record(5).unwrap()[0], b'*', "the flag kept");
    assert_eq!(look.record(4).unwrap(), look.record(1).unwrap());
    let reopened = Table::open(&look.table.path).unwrap();
    assert_eq!(reopened.count, 5);
}

/// Review M5: the import carries a field's null and short bits, set or cleared.
#[test]
fn a_fields_bit_is_set_and_cleared() {
    let bit = Some(table::Bit {
        byte: 1,
        mask: 0b100,
    });
    let mut record = vec![0, 0, 0b001];
    put_bit(&mut record, Some(1), bit, true);
    assert_eq!(record, [0, 0, 0b101]);
    put_bit(&mut record, Some(1), bit, false);
    assert_eq!(record, [0, 0, 0b001]);
    put_bit(&mut record, None, bit, true);
    put_bit(&mut record, Some(1), None, true);
    put_bit(&mut record, Some(5), bit, true);
    assert_eq!(record, [0, 0, 0b001], "no flags, no bit, past the end");
}

/// A Visual FoxPro table of `fields` (a nullable `C` each, by name and length) and a `_NullFlags` of
/// `flags` bytes, with `records`, written as `name` in `dir`.
fn nullable_table(
    dir: &std::path::Path,
    name: &str,
    (fields, flags): (&[(&str, u8)], u8),
    records: &[&[u8]],
) -> std::path::PathBuf {
    use crate::fixture::{Spec, spec, table};
    let mut specs: Vec<Spec<'_>> = (fields.iter())
        .map(|&(name, len)| Spec {
            flags: 0x02,
            ..spec(name, b'C', len, 0)
        })
        .collect();
    specs.push(Spec {
        flags: 0x05,
        ..spec("_NullFlags", b'0', flags, 0)
    });
    let path = dir.join(name);
    std::fs::write(&path, table(0x30, &specs, 263, records)).unwrap();
    path
}

/// Review M5: a null field imported stays null and a value stays a value, by the target's own bits:
/// the source's nine nullable fields keep NAME's bit in the second byte of its `_NullFlags`, the
/// target's one field in the first.
#[test]
fn the_import_carries_the_null_bits_to_the_targets_places() {
    let dir = tempfile::tempdir().unwrap();
    let nine = [
        ("A", 1),
        ("B", 1),
        ("C", 1),
        ("D", 1),
        ("E", 1),
        ("F", 1),
        ("G", 1),
        ("H", 1),
        ("NAME", 4),
    ];
    // The first record's NAME null (bit 0 of byte 1), the second's a value with A..H null.
    let source = nullable_table(
        dir.path(),
        "source.dbf",
        (&nine, 2),
        &[b"abcdefgh    \x00\x01", b"        Ivan\xff\x00"],
    );
    let target = nullable_table(dir.path(), "target.dbf", (&[("NAME", 4)], 1), &[]);
    let mut look = Look::open(&target, Options::default(), (80, 25)).unwrap();
    let name = look.table.fields[0].clone();
    assert!(name.null.is_some(), "NAME is nullable in the target");
    assert_eq!(look.import(&source).unwrap(), 2);
    let flags = look.table.null_flags;
    let first = look.record(1).unwrap();
    assert!(value::is_null(&name, &first, flags), "null: {first:?}");
    let second = look.record(2).unwrap();
    assert!(
        !value::is_null(&name, &second, flags),
        "a value: {second:?}"
    );
    assert_eq!(&second[1..5], b"Ivan");
}

/// Hardening: the source's own `_NullFlags` (same name, kind and length as the target's) is not copied
/// over the bits carried to the target's places.
#[test]
fn the_sources_null_flags_field_is_not_copied_over_the_carried_bits() {
    let dir = tempfile::tempdir().unwrap();
    // X null (bit 0), NAME a value; the target's NAME at bit 0.
    let source = nullable_table(
        dir.path(),
        "source.dbf",
        (&[("X", 2), ("NAME", 4)], 1),
        &[b"ab    \x02"],
    );
    let target = nullable_table(dir.path(), "target.dbf", (&[("NAME", 4)], 1), &[]);
    let mut look = Look::open(&target, Options::default(), (80, 25)).unwrap();
    assert_eq!(look.import(&source).unwrap(), 1);
    let name = look.table.fields[0].clone();
    let record = look.record(1).unwrap();
    assert!(
        value::is_null(&name, &record, look.table.null_flags),
        "NAME's own bit carried, not the source's byte: {record:?}"
    );
}
