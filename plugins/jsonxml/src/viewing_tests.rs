use super::*;
use crate::document::tests::{json_document, xml_document};

#[test]
fn names_become_file_names() {
    assert_eq!(file_name("a/b:c*?"), "a_b_c__");
    assert_eq!(file_name("tab\there"), "tab_here");
    assert_eq!(file_name(" .. "), "document");
    assert_eq!(file_name("plain.json"), "plain.json");
    let long = file_name(&format!("{}.json", "\u{44f}".repeat(5000)));
    assert_eq!(long.chars().count(), MOST_NAME);
    assert!(long.ends_with("\u{44f}.json"));
    assert_eq!(file_name(&"a.".repeat(500)).chars().count(), MOST_NAME);
    // An extension of ten characters with its dot is kept; a longer one is no extension.
    let ten = file_name(&format!("{}.123456789", "b".repeat(200)));
    assert!(ten.ends_with("b.123456789"), "{ten}");
    let eleven = file_name(&format!("{}.1234567890", "b".repeat(200)));
    assert_eq!(eleven, "b".repeat(MOST_NAME));
}

/// The panel's names are its own: the viewer is given the document's keys.
#[test]
fn a_json_group_has_the_documents_keys() {
    let document = json_document(r#"{"a/b": 1, "a": 2, "a": 3, "": 4, "x~": 5}"#);
    let names = ["a~1b", "a", "a (2)", "\"\"", "x~0"].map(String::from);
    let text = String::from_utf8(group(&document, "/", &names).unwrap()).unwrap();
    let expected = "{\n  \"a/b\": 1,\n  \"a\": 2,\n  \"a\": 3,\n  \"\": 4,\n  \"x~\": 5\n}\n";
    assert_eq!(text, expected);
}

#[test]
fn a_json_group_is_one_object() {
    let document = json_document(r#"{"a": "x\"y", "b": {"c": [1, 2]}, "d": 3}"#);
    let names = ["a".to_string(), "b".to_string()];
    let text = String::from_utf8(group(&document, "/", &names).unwrap()).unwrap();
    assert_eq!(
        text,
        "{\n  \"a\": \"x\\\"y\",\n  \"b\": {\"c\": [1, 2]}\n}\n"
    );
    assert!(group(&document, "/", &["none".to_string()]).is_err());
}

#[test]
fn an_xml_group_is_each_entry_after_its_path() {
    let document = xml_document("<r a=\"1\"><b>t</b><c><d/></c></r>");
    let names = ["@a".to_string(), "b".to_string(), "c".to_string()];
    let text = String::from_utf8(group(&document, "/r", &names).unwrap()).unwrap();
    assert_eq!(
        text,
        "<!-- /r/@a -->\n1\n<!-- /r/b -->\nt\n<!-- /r/c -->\n<c><d/></c>\n"
    );
}

#[test]
fn json_strings_are_quoted() {
    assert_eq!(quoted("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
    // The controls below the blank are escaped, the blank and all after it are not.
    assert_eq!(quoted("\u{1f} \u{7f}\u{44f}"), "\"\\u001f \u{7f}\u{44f}\"");
}

#[test]
fn the_spool_writes_files_and_goes_with_the_plugin() {
    let mut spool = Spool::new();
    let first = spool.write("a/b.json", b"{}").unwrap();
    let second = spool.write("a/b.json", b"[]").unwrap();
    assert_ne!(first, second);
    assert_eq!(std::fs::read(&first).unwrap(), b"{}");
    assert!(
        first
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("a_b.json")
    );
    let folder = first.parent().unwrap().to_path_buf();
    let other = Spool::new().write("a", b"").unwrap();
    assert_ne!(
        other.parent(),
        Some(folder.as_path()),
        "a folder nobody foresees"
    );
    drop(spool);
    assert!(!folder.exists());
    assert!(Spool::new().folder.as_ref().is_none(), "made when needed");
}
