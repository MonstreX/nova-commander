use super::*;
use crate::{json, xml};

pub(crate) fn json_document(text: &str) -> Document {
    let tree = json::parse(Source::Memory(text.as_bytes().to_vec()), &mut |_| true).unwrap();
    Document::new(tree, "doc.json".to_string())
}

pub(crate) fn xml_document(text: &str) -> Document {
    let tree = xml::parse(Source::Memory(text.as_bytes().to_vec()), &mut |_| true).unwrap();
    Document::new(tree, "doc.xml".to_string())
}

fn shown(entries: &[FileEntry]) -> Vec<(String, bool, u64, String)> {
    (entries.iter())
        .map(|entry| {
            let own = (entry.name.clone(), entry.is_dir, entry.size);
            (own.0, own.1, own.2, entry.description.clone())
        })
        .collect()
}

fn whole(document: &mut Document, path: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buffer = [0; 5];
    loop {
        let read = document.read(path, out.len() as u64, &mut buffer).unwrap();
        if read == 0 {
            return out;
        }
        out.extend_from_slice(&buffer[..read]);
    }
}

const PEOPLE: &str = r#"{"name": "Ann\tLee", "tags": ["a", "b", "c"], "home": {"city": "Kyiv"}}"#;

#[test]
fn folders_list_their_values_in_the_description() {
    let document = json_document(PEOPLE);
    let own = |name: &str, dir, size, description: &str| {
        (name.to_string(), dir, size, description.to_string())
    };
    assert_eq!(
        shown(&document.list("/").unwrap()),
        [
            own("name", false, 7, "Ann Lee"),
            own("tags", true, 15, "[3]"),
            own("home", true, 16, "{1}"),
        ]
    );
    assert_eq!(
        shown(&document.list("/home").unwrap()),
        [own("city", false, 4, "Kyiv")]
    );
    assert_eq!(
        document.list("/name").unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        document.list("/none").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn objects_as_files_are_their_text() {
    let mut document = json_document(PEOPLE);
    document.as_files = true;
    let listed = document.list("/").unwrap();
    assert!(listed.iter().all(|entry| !entry.is_dir));
    assert_eq!(whole(&mut document, "/home"), br#"{"city": "Kyiv"}"#);
    assert_eq!(
        document.list("/").unwrap().len(),
        3,
        "the root stays a folder"
    );
    assert!(document.list("/home").is_err());
}

#[test]
fn a_file_is_read_in_pieces_a_value_unescaped() {
    let mut document = json_document(PEOPLE);
    assert_eq!(whole(&mut document, "/name"), b"Ann\tLee");
    assert_eq!(whole(&mut document, "/tags/2"), b"c");
    assert_eq!(whole(&mut document, "/name"), b"Ann\tLee");
    assert!(document.read("/tags", 0, &mut [0; 4]).is_err(), "a folder");
    assert!(document.read("/", 0, &mut [0; 4]).is_err(), "the root");
    assert_eq!(document.bytes(0).unwrap(), PEOPLE.as_bytes());
}

#[test]
fn stat_finds_one_entry() {
    let document = json_document(PEOPLE);
    let entry = document.stat("/home/city").unwrap();
    assert_eq!(
        (entry.name.as_str(), entry.is_dir, entry.size),
        ("city", false, 4)
    );
    assert!(document.stat("/home").unwrap().is_dir);
    assert!(document.stat("/").unwrap().is_dir);
    assert!(document.stat("/x").is_err());
}

#[test]
fn ctrl_g_takes_the_value_on_one_line_cut() {
    let document = json_document(PEOPLE);
    assert_eq!(document.value_line("/name", 1024).unwrap(), "Ann Lee");
    assert_eq!(document.value_line("/name", 3).unwrap(), "Ann");
    assert_eq!(
        document.value_line("/home", 1024).unwrap(),
        r#"{"city": "Kyiv"}"#
    );
}

#[test]
fn paths_are_json_pointers_and_xpaths() {
    let document = json_document(r#"{"a/b": {"c": 1}}"#);
    assert_eq!(document.pointer("/a~1b/c"), "/a~1b/c");
    assert_eq!(document.pointer("/"), "");
    assert_eq!(document.pointer(""), "");
    assert_eq!(document.prefix(), "json");
    let document = xml_document("<r><a x=\"1\">t<b/></a><a/></r>");
    assert_eq!(document.pointer("/r/a[1]/@x"), "/r/a[1]/@x");
    assert_eq!(document.pointer("/r/a[1]/#text"), "/r/a[1]/text()");
    assert_eq!(document.pointer("/#comment"), "/comment()");
    assert_eq!(document.pointer("/r/#text[2]"), "/r/text()[2]");
    assert_eq!(document.prefix(), "xml");
    assert_eq!(path_of_pointer("a/b/"), "/a/b");
    assert_eq!(path_of_pointer(" /a "), "/a");
    assert_eq!(path_of_pointer(""), "/");
}

#[test]
fn a_pointer_is_gone_to_as_a_folder_or_a_file_in_one() {
    let mut document = json_document(PEOPLE);
    let place = |document: &Document, path: &str| document.place(path).unwrap();
    assert_eq!(place(&document, "/home"), ("/home".to_string(), None));
    assert_eq!(
        place(&document, "/home/city"),
        ("/home".to_string(), Some("city".to_string()))
    );
    assert_eq!(
        place(&document, "/name"),
        ("/".to_string(), Some("name".to_string()))
    );
    assert_eq!(place(&document, "/"), ("/".to_string(), None));
    assert!(document.place("/nowhere").is_err());
    document.as_files = true;
    assert_eq!(
        place(&document, "/home"),
        ("/".to_string(), Some("home".to_string()))
    );
}

#[test]
fn folders_written_out_are_named_by_their_format() {
    let document = json_document(PEOPLE);
    assert_eq!(document.extension(document.node("/home").unwrap()), ".json");
    assert_eq!(document.extension(document.node("/name").unwrap()), ".txt");
    let document = xml_document("<r><a><b/></a></r>");
    assert_eq!(document.extension(document.node("/r/a").unwrap()), ".xml");
    assert!(document.file().is_none());
}
