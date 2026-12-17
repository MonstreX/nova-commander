use super::*;

#[test]
fn the_first_character_tells_the_format() {
    assert_eq!(sniff(b"  {\"a\": 1}"), Some(Format::Json));
    assert_eq!(sniff(b"\xEF\xBB\xBF[1]"), Some(Format::Json));
    assert_eq!(sniff(b"// c\n{}"), Some(Format::Json));
    assert_eq!(sniff(b"\r\n<?xml?><a/>"), Some(Format::Xml));
    assert_eq!(sniff(b"plain"), None);
    assert_eq!(sniff(b"   "), None);
    assert_eq!(sniff(b""), None);
}

#[test]
fn enter_takes_json_and_xml_names_only() {
    for name in ["a.json", "B.JSON", "c.xml", "d.xsd", "e.geojson", "f.xaml"] {
        assert!(enter_takes(Path::new(name)), "{name}");
    }
    for name in ["a.txt", "b", "c.svg", "d.json.bak"] {
        assert!(!enter_takes(Path::new(name)), "{name}");
    }
}

#[test]
fn a_file_is_sniffed_by_its_head() {
    let folder = tempfile::tempdir().unwrap();
    let json = folder.path().join("a.data");
    std::fs::write(&json, " [1]").unwrap();
    let text = folder.path().join("b.data");
    std::fs::write(&text, "text").unwrap();
    assert_eq!(sniff_file(&json), Some(Format::Json));
    assert_eq!(sniff_file(&text), None);
    assert_eq!(sniff_file(&folder.path().join("none")), None);
}

#[test]
fn a_command_names_a_file_or_the_clipboard_and_a_pointer() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("Local State");
    std::fs::write(&file, "{}").unwrap();
    let base = Some(folder.path());
    let named_file = |pointer: &str| Named::File {
        path: file.clone(),
        pointer: pointer.to_string(),
    };
    assert_eq!(named("Local State", base), Some(named_file("")));
    assert_eq!(named(" \"Local State\" ", base), Some(named_file("")));
    assert_eq!(named("Local State:/a/b", base), Some(named_file("/a/b")));
    assert_eq!(named("Local State:/a:b", base), Some(named_file("/a:b")));
    let full = file.display().to_string();
    assert_eq!(named(&format!("{full}:/x"), None), Some(named_file("/x")));
    let clipboard = |pointer: &str| {
        Some(Named::Clipboard {
            pointer: pointer.to_string(),
        })
    };
    assert_eq!(named("clipboard:", base), clipboard(""));
    assert_eq!(named("Clipboard:/a", base), clipboard("/a"));
    assert_eq!(named("clipboard", base), clipboard(""));
    assert_eq!(
        named("clipboards", base),
        Some(Named::File {
            path: folder.path().join("clipboards"),
            pointer: String::new(),
        })
    );
    assert_eq!(named("  ", base), None);
}

#[test]
fn failures_are_told_with_their_offset() {
    let bad = Failure::Bad {
        offset: 7,
        what: crate::json::EMPTY,
    };
    assert_eq!(
        failure_lines(&bad),
        Some(vec![
            "The JSON document is empty".to_string(),
            "File offset: 7".to_string()
        ])
    );
    let syntax = Failure::Syntax {
        offset: 3,
        text: "bad".to_string(),
    };
    assert_eq!(failure_lines(&syntax).unwrap()[1], "File offset: 3");
    assert_eq!(failure_lines(&Failure::Stopped), None);
    assert_eq!(failure_lines(&Failure::NoFolder), None);
    let io = Failure::Io(std::io::Error::other("gone"));
    assert_eq!(failure_lines(&io), Some(vec!["gone".to_string()]));
}

#[test]
fn either_format_is_parsed() {
    let json = parse(Source::Memory(b"[1]".to_vec()), Format::Json, &mut |_| true);
    assert_eq!(json.unwrap().format, Format::Json);
    let xml = parse(Source::Memory(b"<a/>".to_vec()), Format::Xml, &mut |_| true);
    assert_eq!(xml.unwrap().format, Format::Xml);
}
