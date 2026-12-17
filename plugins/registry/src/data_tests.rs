use super::*;

const DWORD_7: [u8; 4] = [7, 0, 0, 0];

#[test]
fn a_types_name_or_its_number() {
    assert_eq!(type_name(kinds::EXPAND_SZ), "REG_EXPAND_SZ");
    assert_eq!(type_name(0x2A), "0x2A");
}

/// Each value written out as a file and read back is the same value.
#[test]
fn a_value_survives_its_file() {
    let cases: [(u32, Vec<u8>, &[u8]); 8] = [
        (kinds::SZ, text_bytes("héllo"), "héllo".as_bytes()),
        (kinds::EXPAND_SZ, text_bytes("%PATH%"), b"%PATH%"),
        (kinds::SZ, text_bytes("a\r\nb"), b"a\r\nb"),
        (kinds::MULTI_SZ, utf16("one\0two\0\0"), b"one\r\ntwo"),
        (kinds::DWORD, DWORD_7.to_vec(), b"7"),
        (kinds::DWORD_BIG_ENDIAN, vec![0, 0, 1, 0], b"256"),
        (
            kinds::QWORD,
            u64::MAX.to_le_bytes().to_vec(),
            b"18446744073709551615",
        ),
        (kinds::BINARY, vec![0, 255, 1], &[0, 255, 1]),
    ];
    for (kind, data, file) in cases {
        assert_eq!(to_file(kind, &data), file, "{kind}");
        let back = from_file(kind, shape(kind, &data), file);
        assert_eq!(back, Ok(data), "{kind}");
    }
}

/// What would be lost as text goes byte for byte.
#[test]
fn a_value_that_is_not_whole_for_its_type_is_bytes() {
    let cases: [(u32, &[u8]); 6] = [
        (kinds::SZ, &[b'a', 0, 0, 0, b'b', 0]),
        (kinds::SZ, &[b'a', 0, b'b']),
        (kinds::SZ, &[0, 0xD8, 0, 0]),
        (kinds::MULTI_SZ, &[0, 0, b'a', 0, 0, 0, 0, 0]),
        (kinds::DWORD, &[1, 2, 3]),
        (kinds::QWORD, &DWORD_7),
    ];
    for (kind, data) in cases {
        assert_eq!(shape(kind, data), Shape::Bytes, "{kind} {data:?}");
        assert_eq!(to_file(kind, data), data);
        assert_eq!(from_file(kind, Shape::Bytes, data).unwrap(), data);
    }
    assert_eq!(shape(kinds::SZ, &[]), Shape::Text);
    assert_eq!(shape(kinds::MULTI_SZ, &[0, 0]), Shape::Lines);
}

#[test]
fn a_text_file_in_either_encoding() {
    let expected = Ok(text_bytes("ä"));
    let read = |bytes: &[u8]| from_file(kinds::SZ, Shape::Text, bytes);
    assert_eq!(read("ä".as_bytes()), expected);
    assert_eq!(read(b"\xEF\xBB\xBF\xC3\xA4"), expected);
    assert_eq!(read(b"\xFF\xFE\xE4\x00"), expected);
    assert!(read(&[0xE4]).is_err());
    let lines = from_file(kinds::MULTI_SZ, Shape::Lines, b"a\n\nb\r\n");
    assert_eq!(lines, Ok(utf16("a\0b\0\0")), "an empty string would end it");
}

#[test]
fn numbers_typed() {
    assert_eq!(parse_number(" 10 "), Some(10));
    assert_eq!(parse_number("0x10"), Some(16));
    assert_eq!(parse_number("0XfF"), Some(255));
    for text in ["", "0x", "ten", "-1", "+1", "0x+1", "18446744073709551616"] {
        assert_eq!(parse_number(text), None, "{text}");
    }
    let line = |kind, text: &str| from_line(kind, Shape::Number, text);
    assert_eq!(line(kinds::DWORD, "7"), Ok(DWORD_7.to_vec()));
    assert_eq!(line(kinds::DWORD, "0xFFFFFFFF"), Ok(vec![255; 4]));
    let error = line(kinds::DWORD, "4294967296").unwrap_err();
    assert!(
        error.contains("4294967296") && error.contains("REG_DWORD"),
        "{error}"
    );
    assert_eq!(line(kinds::QWORD, "4294967296").unwrap().len(), 8);
}

#[test]
fn bytes_typed() {
    assert_eq!(parse_hex("01 AB,ff"), Some(vec![1, 0xAB, 0xFF]));
    assert_eq!(parse_hex("01abFF"), Some(vec![1, 0xAB, 0xFF]));
    assert_eq!(parse_hex("1 2"), Some(vec![1, 2]));
    assert_eq!(parse_hex("  "), Some(vec![]));
    for text in ["123", "0g", "é", "+1"] {
        assert_eq!(parse_hex(text), None, "{text}");
    }
    assert_eq!(hex(&[1, 0xAB]), "01 AB");
    assert!(from_line(kinds::BINARY, Shape::Bytes, "xyz").is_err());
}

#[test]
fn a_line_to_edit_or_the_editors_work() {
    assert_eq!(to_line(kinds::SZ, &text_bytes("a b")).unwrap(), "a b");
    assert_eq!(to_line(kinds::SZ, &text_bytes("a\nb")), None);
    assert_eq!(to_line(kinds::MULTI_SZ, &utf16("a\0\0")), None);
    assert_eq!(to_line(kinds::DWORD, &DWORD_7).unwrap(), "7");
    assert_eq!(to_line(kinds::BINARY, &[1, 2]).unwrap(), "01 02");
    assert_eq!(to_line(kinds::DWORD, &[1]).unwrap(), "01");
    assert_eq!(from_line(kinds::SZ, Shape::Text, "x"), Ok(text_bytes("x")));
    let one = from_line(kinds::MULTI_SZ, Shape::Lines, "x");
    assert_eq!(one, Ok(utf16("x\0\0")));
    let none = from_line(kinds::MULTI_SZ, Shape::Lines, "");
    assert_eq!(none, Ok(utf16("\0")));
}

#[test]
fn another_type_says_the_same_where_it_can() {
    let ten = data_of("10");
    assert_eq!(converted(kinds::SZ, &ten, kinds::DWORD), [10, 0, 0, 0]);
    assert_eq!(converted(kinds::DWORD, &DWORD_7, kinds::SZ), data_of("7"));
    let wide = converted(kinds::DWORD, &DWORD_7, kinds::QWORD);
    assert_eq!(wide, 7u64.to_le_bytes());
    assert_eq!(converted(kinds::SZ, &ten, kinds::EXPAND_SZ), ten);
    let lines = converted(kinds::SZ, &ten, kinds::MULTI_SZ);
    assert_eq!(lines, utf16("10\0\0"));
    // What cannot be said keeps its bytes.
    let word = data_of("ten");
    assert_eq!(converted(kinds::SZ, &word, kinds::DWORD), word);
    assert_eq!(converted(kinds::SZ, &word, kinds::BINARY), word);
    assert_eq!(converted(kinds::BINARY, &DWORD_7, kinds::DWORD), DWORD_7);
}

fn data_of(text: &str) -> Vec<u8> {
    text_bytes(text)
}

#[test]
fn a_new_files_type() {
    assert_eq!(guess_kind(b"text\r\n\tmore"), kinds::SZ);
    assert_eq!(guess_kind(b""), kinds::BINARY);
    assert_eq!(guess_kind(&[1, 2]), kinds::BINARY);
    assert_eq!(guess_kind(&[0xFF]), kinds::BINARY);
}

#[test]
fn the_column_shows_a_value_on_one_line() {
    assert_eq!(describe(kinds::SZ, &text_bytes("a\r\nb")), "a  b");
    assert_eq!(
        describe(kinds::MULTI_SZ, &utf16("a\0b c\0\0")),
        "\"a\" \"b c\""
    );
    assert_eq!(describe(kinds::DWORD, &DWORD_7), "0x00000007 (7)");
    let quad = describe(kinds::QWORD, &255u64.to_le_bytes());
    assert_eq!(quad, "0x00000000000000FF (255)");
    assert_eq!(describe(kinds::BINARY, &[1, 2]), "01 02");
    let long = describe(kinds::BINARY, &[0; 65]);
    assert_eq!(long.chars().count(), 64 * 3 + 1);
    assert!(long.ends_with(" …"));
    let long = describe(kinds::SZ, &text_bytes(&"я".repeat(300)));
    assert_eq!(long.chars().count(), 256);
}
