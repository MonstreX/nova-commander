use super::*;
use crate::source::Source;

fn node(kind: Kind, start: u64, end: u64) -> Node {
    let mut node = Node::new("n".to_string(), kind, start);
    node.end = end;
    node
}

fn whole(source: &Source, node: &Node) -> Vec<u8> {
    let mut opened = source.open().unwrap();
    let output = output(&mut opened, node).unwrap();
    let mut out = Vec::new();
    let mut buffer = [0; 4093];
    loop {
        let read = read(&mut opened, &output, out.len() as u64, &mut buffer).unwrap();
        if read == 0 {
            return out;
        }
        out.extend_from_slice(&buffer[..read]);
    }
}

#[test]
fn each_kind_writes_out_its_value() {
    let text = br#"{"s": "a\nb", "n": 12} <t>x &amp; y</t>"#;
    let source = Source::Memory(text.to_vec());
    assert_eq!(whole(&source, &node(Kind::Str, 6, 12)), b"a\nb");
    assert_eq!(whole(&source, &node(Kind::Plain, 19, 21)), b"12");
    assert_eq!(whole(&source, &node(Kind::Object, 0, 22)), &text[..22]);
    assert_eq!(whole(&source, &node(Kind::Leaf, 26, 35)), b"x & y");
    let mut attribute = node(Kind::Attribute, 0, 0);
    attribute.value = Some("v=1".into());
    assert_eq!(whole(&source, &attribute), b"v=1");
}

#[test]
fn a_read_past_the_end_reads_nothing() {
    let source = Source::Memory(b"[12345]".to_vec());
    let mut opened = source.open().unwrap();
    let plain = node(Kind::Plain, 1, 6);
    let raw = output(&mut opened, &plain).unwrap();
    let mut buffer = [0; 8];
    assert_eq!(read(&mut opened, &raw, 3, &mut buffer).unwrap(), 2);
    assert_eq!(&buffer[..2], b"45");
    assert_eq!(read(&mut opened, &raw, 9, &mut buffer).unwrap(), 0);
    let made = Output::Made(b"abc".to_vec());
    assert_eq!(read(&mut opened, &made, 9, &mut buffer).unwrap(), 0);
}

#[test]
fn the_preview_is_one_line_cut() {
    let long = format!("\"{}\"", "word ".repeat(200));
    let source = Source::Memory(long.clone().into_bytes());
    let mut opened = source.open().unwrap();
    let shown = preview(&mut opened, &node(Kind::Str, 0, long.len() as u64));
    assert_eq!(shown.chars().count(), PREVIEW_CHARS);
    assert!(shown.starts_with("word word"));
    assert_eq!(one_line("  a\r\n\t b\u{1}c  ", 100), "a b c");
    assert_eq!(one_line("abcdef", 3), "abc");
}

/// The column reads only the start of a value: what comes after 512 bytes is not shown.
#[test]
fn the_preview_reads_the_values_start_only() {
    let text = format!("{}late", " ".repeat(512));
    let source = Source::Memory(text.clone().into_bytes());
    let mut opened = source.open().unwrap();
    let late = node(Kind::Plain, 0, text.len() as u64);
    assert_eq!(preview(&mut opened, &late), "");
    let early = node(Kind::Plain, 508, text.len() as u64);
    assert_eq!(preview(&mut opened, &early), "late");
}

#[test]
fn a_file_is_read_in_pieces() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("big.json");
    let text = format!("[{}]", "7".repeat(3 << 20));
    std::fs::write(&path, &text).unwrap();
    let source = Source::File(path);
    assert_eq!(source.size(), text.len() as u64);
    let all = whole(&source, &node(Kind::Array, 0, text.len() as u64));
    assert_eq!(all, text.as_bytes());
    let mut opened = source.open().unwrap();
    assert_eq!(opened.bytes(text.len() as u64 - 2, 10).unwrap(), b"7]");
    assert!(opened.bytes(text.len() as u64 + 5, 10).unwrap().is_empty());
    assert!(Source::File(folder.path().join("none")).open().is_err());
}
