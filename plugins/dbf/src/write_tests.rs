//! A table written: a record, one appended, the header, a pack.

use super::*;
use crate::fixture::{self, spec};

fn people() -> (tempfile::TempDir, std::path::PathBuf) {
    let fields = [spec("NAME", b'C', 6, 0), spec("SUM", b'N', 4, 0)];
    let records: [&[u8]; 3] = [b"Ivan     1", b"*Petr     2", b"Sidr     3"];
    fixture::file("people.dbf", &fixture::table(0x03, &fields, 0, &records))
}

#[test]
fn a_record_written_and_one_appended() {
    let (_dir, path) = people();
    let mut table = Table::open_as(&path, true).unwrap();
    assert!(table.writable);
    let mut record = table.record(1).unwrap();
    record[1..7].copy_from_slice(b"Ivanov");
    table.write_record(1, &record).unwrap();
    let blank = table.blank_record();
    assert_eq!(blank, b"           ");
    assert_eq!(table.append(&blank).unwrap(), 4);
    let mut again = Table::open(&path).unwrap();
    assert_eq!(&again.record(1).unwrap()[1..7], b"Ivanov");
    assert_eq!(again.count, 4);
    assert_eq!(again.header.records, 4);
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes.last(), Some(&0x1a), "the end-of-file mark");
}

#[test]
fn a_read_only_table_is_not_written() {
    let (_dir, path) = people();
    let mut table = Table::open(&path).unwrap();
    assert!(!table.writable);
    let record = table.record(1).unwrap();
    assert!(table.write_record(1, &record).is_err());
    assert!(table.append(&record).is_err());
    assert!(table.pack().is_err());
    let mut writable = Table::open_as(&path, true).unwrap();
    assert!(writable.write_record(9, &record).is_err(), "no record 9");
}

#[test]
fn the_header_keeps_its_changes() {
    let (_dir, path) = people();
    let mut table = Table::open_as(&path, true).unwrap();
    table.header.kind = 0x83;
    table.header.updated = [126, 12, 3];
    table.save_header().unwrap();
    let again = Table::open(&path).unwrap();
    assert_eq!(again.header.kind, 0x83);
    assert_eq!(again.header.updated, [126, 12, 3]);
}

#[test]
fn a_pack_leaves_the_kept_records() {
    let (_dir, path) = people();
    let mut table = Table::open_as(&path, true).unwrap();
    assert_eq!(table.pack().unwrap(), 2);
    assert_eq!(table.count, 2);
    assert_eq!(&table.record(2).unwrap()[1..5], b"Sidr");
    let again = Table::open(&path).unwrap();
    assert_eq!(again.count, 2);
    let len = std::fs::metadata(&path).unwrap().len();
    assert_eq!(len, u64::from(again.header.start) + 2 * 11 + 1);
    assert!(!path.with_file_name("people.dbf.pack").exists());
}

/// Review I6: a packed file that cannot take the table's name (another program holds the table without
/// letting it be replaced) leaves the table as it was, open and writable, and its scratch file gone.
#[cfg(windows)]
#[test]
fn a_pack_that_cannot_replace_the_table_leaves_it_as_it_was() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_dir, path) = people();
    let before = std::fs::read(&path).unwrap();
    let mut table = Table::open_as(&path, true).unwrap();
    // Read and write shared, delete not: the table's name cannot be taken while this is open.
    let holder = std::fs::File::options()
        .read(true)
        .share_mode(0x1 | 0x2)
        .open(&path)
        .unwrap();
    assert!(table.pack().is_err(), "the name held");
    assert_eq!(std::fs::read(&path).unwrap(), before, "the table unchanged");
    assert!(
        !path.with_file_name("people.dbf.pack").exists(),
        "no scratch"
    );
    assert_eq!(table.count, 3, "the deleted record still there");
    assert_eq!(table.record(2).unwrap()[0], b'*');
    assert_eq!(&table.record(3).unwrap()[1..5], b"Sidr");
    assert!(table.writable, "open for writing again");
    let mut record = table.record(1).unwrap();
    record[1..5].copy_from_slice(b"Olga");
    table.write_record(1, &record).unwrap();
    assert_eq!(
        &Table::open(&path).unwrap().record(1).unwrap()[1..5],
        b"Olga"
    );
    drop(holder);
    assert_eq!(table.pack().unwrap(), 2, "let go: packed");
}
