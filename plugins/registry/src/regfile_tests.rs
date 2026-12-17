use nc_plugin_sdk::system::registry::Root;

use super::*;

fn place(key: &str) -> Place {
    Place::new(Root::CurrentUser, key)
}

fn text(sections: &[Section]) -> String {
    decoded(&write(sections).unwrap())
}

fn read(body: &str) -> Result<Vec<Section>, Bad> {
    parse(format!("{HEADER}\r\n\r\n{body}").as_bytes())
}

#[test]
fn a_file_as_the_registry_editor_writes_it() {
    let section = Section::key(place(r"Software\x"))
        .value("", Some((kinds::SZ, data::text_bytes("d"))))
        .value(
            r#"a "b" \c"#,
            Some((kinds::SZ, data::text_bytes(r#"C:\x "y""#))),
        )
        .value("n", Some((kinds::DWORD, vec![0x1F, 0, 0, 0])))
        .value("b", Some((kinds::BINARY, vec![1, 0xAB])))
        .value("q", Some((kinds::QWORD, vec![7, 0, 0, 0, 0, 0, 0, 0])))
        .value("gone", None);
    let written = text(&[section, Section::deleted(place(r"Software\old"))]);
    let expected = [
        "Windows Registry Editor Version 5.00",
        "",
        r"[HKEY_CURRENT_USER\Software\x]",
        "@=\"d\"",
        r#""a \"b\" \\c"="C:\\x \"y\"""#,
        "\"n\"=dword:0000001f",
        "\"b\"=hex:01,ab",
        "\"q\"=hex(b):07,00,00,00,00,00,00,00",
        "\"gone\"=-",
        "",
        r"[-HKEY_CURRENT_USER\Software\old]",
        "",
        "",
    ];
    assert_eq!(written, expected.join("\r\n"));
}

/// Every value, odd ones too, is read back with the very bytes written.
#[test]
fn what_is_written_is_read_back() {
    let odd: Vec<Content> = vec![
        (kinds::SZ, data::text_bytes("two\r\nlines")),
        (kinds::SZ, data::utf16("no end")),
        (kinds::SZ, vec![]),
        (kinds::SZ, data::text_bytes("")),
        (kinds::SZ, data::text_bytes("ends with \\")),
        (kinds::EXPAND_SZ, data::text_bytes("%PATH%")),
        (kinds::MULTI_SZ, data::utf16("a\0b\0\0")),
        (kinds::DWORD, vec![1, 2]),
        (kinds::BINARY, (0..=255).collect()),
        (kinds::NONE, vec![]),
        (0x1234, vec![9]),
    ];
    let mut section = Section::key(place(r"a [b]\c]"));
    for (index, content) in odd.into_iter().enumerate() {
        section = section.value(&format!("v{index}=\"\\"), Some(content));
    }
    let sections = vec![
        section,
        Section::deleted(place("text/html")),
        Section::key(place("")).value("x", None),
    ];
    assert_eq!(parse(&write(&sections).unwrap()), Ok(sections));
}

/// As the registry editor writes them: 24 bytes on a line, the next line indented.
#[test]
fn many_bytes_go_on_over_lines() {
    let line = |count: u8| {
        let section =
            Section::key(place("x")).value("b", Some((kinds::BINARY, (1..=count).collect())));
        text(&[section])
    };
    let digits = |from: u8, to: u8| {
        let digits: Vec<String> = (from..=to).map(|byte| format!("{byte:02x}")).collect();
        digits.join(",")
    };
    let one = line(24);
    assert!(
        one.contains(&format!("\"b\"=hex:{}\r\n", digits(1, 24))),
        "{one}"
    );
    let two = line(25);
    let expected = format!("\"b\"=hex:{},\\\r\n  19\r\n", digits(1, 24));
    assert!(two.contains(&expected), "{two}");
}

/// A line end in a name would make the rest of it lines of their own - a key deleted, say.
#[test]
fn a_name_never_becomes_lines() {
    let name = "x\"=-\r\n[-HKEY_LOCAL_MACHINE\\SOFTWARE]";
    let section = Section::key(place("k")).value(name, None);
    assert!(write(&[section]).unwrap_err().starts_with("x\"=-[-HKEY"));
    assert!(write(&[Section::key(place("a\nb"))]).is_err());
    assert!(write(&[Section::key(place("a\0b"))]).is_err());
}

#[test]
fn a_file_read_as_people_write_them() {
    let body = "; a comment\n[HKCU\\Software\\x]\n\n  \"a\" = \"one\\\\two\"  \n\
                \"b\"=hex:01,\\\n  02,\\\n  03\n@=DWORD:ff\n\"m\"=\"x\ny\"\n";
    let expected = Section::key(place(r"Software\x"))
        .value("a", Some((kinds::SZ, data::text_bytes(r"one\two"))))
        .value("b", Some((kinds::BINARY, vec![1, 2, 3])))
        .value("", Some((kinds::DWORD, vec![255, 0, 0, 0])))
        .value("m", Some((kinds::SZ, data::text_bytes("x\r\ny"))));
    assert_eq!(read(body), Ok(vec![expected]));
}

#[test]
fn the_old_forms_strings_are_a_byte_a_letter() {
    let body = "REGEDIT4\r\n\r\n[HKEY_CURRENT_USER\\x]\r\n\"e\"=hex(2):25,41,25,00\r\n\
                \"b\"=hex:25,41\r\n";
    let expected = Section::key(place("x"))
        .value("e", Some((kinds::EXPAND_SZ, data::text_bytes("%A%"))))
        .value("b", Some((kinds::BINARY, vec![0x25, 0x41])));
    assert_eq!(parse(body.as_bytes()), Ok(vec![expected]));
}

#[test]
fn a_value_under_a_deleted_key_is_nothing() {
    let sections = read("[-HKCU\\x]\n\"a\"=\"b\"\n").unwrap();
    assert_eq!(sections, [Section::deleted(place("x"))]);
}

/// The registry has names that end with a blank or hold quotes and brackets: read loosely,
/// `[-...\Vendor\ ]` would delete Vendor whole.
#[test]
fn a_keys_name_is_read_to_the_letter() {
    let keys = [
        r"Vendor\ ",
        "Foo ",
        " Foo",
        "\"q\"",
        "br]x[",
        "-a",
        r"a \ b",
    ];
    for key in keys {
        for section in [Section::deleted(place(key)), Section::key(place(key))] {
            let body = write(std::slice::from_ref(&section)).unwrap();
            assert_eq!(parse(&body), Ok(vec![section]), "{key:?}");
        }
    }
    for key in [r"[-HKCU\]", r"[-HKCU\a\]", r"[-HKCU\a\\b]", r"[-HKCU ]"] {
        assert_eq!(read(key).unwrap_err().line, 3, "{key}");
    }
}

#[test]
fn a_bad_line_is_told_by_its_number() {
    let line = |body: &str| read(body).unwrap_err().line;
    assert_eq!(parse(b"hello").unwrap_err().line, 1);
    assert_eq!(parse(b"").unwrap_err().line, 1);
    assert_eq!(line("[HKEY_NONE\\x]"), 3);
    assert_eq!(line("[Computer\\HKEY_CURRENT_USER\\x]"), 3);
    assert_eq!(line("[HKCU\\x"), 3);
    assert_eq!(line("\"a\"=\"before a key\""), 3);
    for value in [
        "\"a\"",
        "\"a\"=dword:xyz",
        "\"a\"=hex:0g",
        "\"a\"=hex(z):00",
        "\"a\"=text",
        "\"a\"=\"b\" c",
        "a=\"b\"",
        "\"open",
    ] {
        assert_eq!(line(&format!("[HKCU\\x]\n{value}")), 4, "{value}");
    }
}

#[test]
fn a_reg_file_by_its_first_line() {
    assert!(is_reg(&write(&[]).unwrap()));
    assert!(is_reg(b"REGEDIT4\r\n"));
    assert!(is_reg(
        b"\xEF\xBB\xBF\r\nWindows Registry Editor Version 5.00\r\n"
    ));
    assert!(!is_reg(b"REGEDIT44"));
    assert!(!is_reg(b""));
}
