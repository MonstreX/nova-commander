//! Memo files of the three layouts, their names by the extension pairs, a field's block number.

use super::*;
use crate::fixture::file;

#[test]
fn the_memo_takes_the_pairs_extension_else_its_own() {
    let fox = |name: &str, pairs: &str| memo_path(Path::new(name), MemoKind::Fox, pairs);
    assert_eq!(fox("a.dbc", DEFAULT_PAIRS), Path::new("a.DCT"));
    assert_eq!(fox("A.DBF", DEFAULT_PAIRS), Path::new("A.FPT"));
    assert_eq!(
        fox("a.dbf", DEFAULT_PAIRS),
        Path::new("a.fpt"),
        "the table's case"
    );
    assert_eq!(
        memo_path(Path::new("b.DBF"), MemoKind::Dbase3, ""),
        Path::new("b.DBT")
    );
    assert_eq!(fox("noext", ":MEM"), Path::new("noext.MEM"));
    assert_eq!(fox("t.xyz", "XYZ:"), Path::new("t"));
}

fn dbase3() -> Vec<u8> {
    let mut bytes = vec![0u8; 512];
    bytes.extend_from_slice(b"first text\x1a\x1a");
    bytes.resize(1024, 0);
    bytes.extend(std::iter::repeat_n(b'x', 600));
    bytes.extend_from_slice(b"\x1a");
    bytes
}

#[test]
fn a_dbase3_text_ends_at_0x1a_over_blocks() {
    let (_folder, path) = file("t.dbt", &dbase3());
    let mut memo = Memo::open(&path, MemoKind::Dbase3).unwrap();
    assert_eq!(memo.read(1).unwrap(), b"first text");
    assert_eq!(memo.read(2).unwrap().len(), 600);
    assert!(memo.read(0).unwrap().is_empty());
    assert!(memo.read(9).is_err(), "past the file");
}

#[test]
fn a_dbase4_text_has_its_length_in_its_head() {
    let mut bytes = vec![0u8; 512];
    bytes[20..22].copy_from_slice(&64u16.to_le_bytes());
    bytes.extend_from_slice(&[0xFF, 0xFF, 0x08, 0x00]);
    bytes.extend_from_slice(&(8u32 + 5).to_le_bytes());
    bytes.extend_from_slice(b"hello and more");
    let (_folder, path) = file("t.dbt", &bytes);
    let mut memo = Memo::open(&path, MemoKind::Dbase4).unwrap();
    assert_eq!(memo.read(8).unwrap(), b"hello");
    assert!(memo.read(1).is_err(), "not a memo block's head");
}

#[test]
fn a_foxpro_text_is_big_endian() {
    let mut bytes = vec![0u8; 512];
    bytes[6..8].copy_from_slice(&64u16.to_be_bytes());
    bytes.extend_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(&300u32.to_be_bytes());
    bytes.extend_from_slice(b"short");
    let (_folder, path) = file("T.FPT", &bytes);
    let mut memo = Memo::open(&path.with_extension("fpt"), MemoKind::Fox).unwrap();
    assert_eq!(memo.read(8).unwrap(), b"short", "as much as the file has");
}

#[test]
fn a_memo_without_a_block_size_is_none() {
    let (_folder, path) = file("t.fpt", &[0u8; 512]);
    assert!(Memo::open(&path, MemoKind::Fox).is_err());
}

#[test]
fn a_fields_block_number_is_binary_or_digits() {
    assert_eq!(block_of(&7i32.to_le_bytes()), 7);
    assert_eq!(block_of(&9i64.to_le_bytes()), 9);
    assert_eq!(block_of(b"        12"), 12);
    assert_eq!(block_of(b"          "), 0);
    assert_eq!(block_of(&(-1i32).to_le_bytes()), 0);
    assert_eq!(kind_of(0x03), None);
    assert_eq!(kind_of(0x30), Some(MemoKind::Fox));
}
