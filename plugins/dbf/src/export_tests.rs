//! The text and HTML exports.

use super::*;
use crate::fixture::sample;
use crate::look::Options;

fn none(_: u64, _: u64) -> bool {
    false
}

fn latin(text: &str) -> Vec<u8> {
    text.chars()
        .map(|ch| u8::try_from(u32::from(ch)).unwrap_or(b'?'))
        .collect()
}

#[test]
fn the_records_are_the_marked_or_all_actual_ones_sorted() {
    let (_dir, mut look) = sample(Options::default());
    let mut export = Export::new("C:\\data\\people.dbf", 3);
    assert_eq!(export.file, "C:\\data\\people");
    assert_eq!(export.path(), "C:\\data\\people.txt");
    assert_eq!(
        look.export_records(&export, &none).unwrap(),
        vec![1, 3],
        "the deleted out"
    );
    export.actual = false;
    export.sort = vec![(1, true)];
    assert_eq!(
        look.export_records(&export, &none).unwrap(),
        vec![3, 2, 1],
        "sums down"
    );
    export.sort = vec![(0, false)];
    assert_eq!(
        look.export_records(&export, &none).unwrap(),
        vec![1, 2, 3],
        "names up"
    );
    look.records.set_mark(3, true);
    look.records.set_mark(1, true);
    export.sort = vec![(1, true)];
    assert_eq!(
        look.export_records(&export, &none).unwrap(),
        vec![3, 1],
        "the marked"
    );
    let stop = |done: u64, _: u64| done > 1;
    assert!(look.export_records(&export, &stop).is_err(), "cancelled");
}

#[test]
fn the_text_pads_or_trims_its_columns() {
    let (_dir, mut look) = sample(Options::default());
    let export = Export::new("people.dbf", 3);
    let sep = separator(&export, false, &latin);
    assert_eq!(sep, vec![b'?'], "the box line is no Latin-1 character");
    let mut out = Vec::new();
    look.write_text(&mut out, &export, &[1, 3], b"|", &latin)
        .unwrap();
    let text = String::from_utf8_lossy(&out).into_owned();
    assert_eq!(
        text,
        "NAME      |SUM     \r\nIvanov    |    1.50\r\n\u{fffd}\u{fffd}\u{fffd}       |  333.25\r\n"
    );
    let trimmed = Export {
        spaces: false,
        heads: false,
        ..export.clone()
    };
    let mut out = Vec::new();
    look.write_text(&mut out, &trimmed, &[1], b";", &latin)
        .unwrap();
    assert_eq!(out, b"Ivanov;1.50\r\n");
    let empty = Export {
        empty: true,
        ..export
    };
    let mut out = Vec::new();
    look.write_text(&mut out, &empty, &[1], b";", &latin)
        .unwrap();
    assert_eq!(out, b"NAME      ;SUM     \r\n");
}

#[test]
fn the_html_is_a_table() {
    let (_dir, mut look) = sample(Options::default());
    let export = Export::new("people.dbf", 3);
    let mut out = Vec::new();
    look.write_html(&mut out, &export, &[1], &latin).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out),
        "<table border=\"2\">\r\n<tr><td>NAME</td><td>SUM</td></tr>\r\n<tr><td>Ivanov</td><td>1.50</td></tr>\r\n</table>\r\n"
    );
}

#[test]
fn the_separator_is_a_character_or_a_hex_byte() {
    let export = Export {
        sep: "09".to_string(),
        ..Export::new("a", 3)
    };
    assert_eq!(separator(&export, false, &latin), vec![9]);
    let export = Export {
        sep: ";".to_string(),
        ..export
    };
    assert_eq!(separator(&export, false, &latin), b";");
    let export = Export {
        separator: false,
        ..export
    };
    assert!(separator(&export, false, &latin).is_empty());
    let windows = |text: &str| text.bytes().collect::<Vec<u8>>();
    let export = Export::new("a", 3);
    assert_eq!(separator(&export, true, &windows), "¦".as_bytes());
    assert_eq!(pad_right_aligned("12345", 3), "345");
    assert_eq!(pad_left_aligned("ab", 4), "ab  ");
}
