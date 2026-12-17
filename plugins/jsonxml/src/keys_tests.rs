use super::*;
use crate::document::tests::{json_document, xml_document};

fn press(key: &str, current: Option<&str>, selected: &[&str]) -> KeyPress {
    KeyPress {
        key: key.to_string(),
        current: current.map(str::to_string),
        selected: selected.iter().map(|name| name.to_string()).collect(),
        ..KeyPress::default()
    }
}

fn command_line(action: Action) -> String {
    match action {
        Action::Answer(KeyAnswer {
            go: Some(KeyGo::CommandLine(text)),
            ..
        }) => text,
        other => panic!("{other:?}"),
    }
}

const DOC: &str = r#"{"a": {"b/c": "long value", "n": 2}, "list": [1, 2]}"#;

#[test]
fn the_keys_and_their_labels() {
    let keys: Vec<_> = panel_keys().into_iter().map(|key| key.key).collect();
    assert_eq!(
        keys,
        [
            "Shift+F7",
            "Ctrl+F",
            "Ctrl+G",
            "Alt+Shift+Ins",
            "F3",
            "Alt+Shift+F3"
        ]
    );
}

#[test]
fn shift_f7_turns_objects_into_files_and_back() {
    let mut document = json_document(DOC);
    let answer = panel_key(&mut document, "/", &press("Shift+F7", None, &[])).unwrap();
    assert_eq!(answer, Action::Answer(KeyAnswer::reread()));
    assert!(document.as_files);
    panel_key(&mut document, "/", &press("Shift+F7", None, &[])).unwrap();
    assert!(!document.as_files);
}

#[test]
fn ctrl_f_and_ctrl_g_fill_the_command_line() {
    let mut document = json_document(DOC);
    let path = |key, current| {
        let mut document = json_document(DOC);
        command_line(panel_key(&mut document, "/a", &press(key, current, &[])).unwrap())
    };
    assert_eq!(path("Ctrl+F", Some("b~1c")), "/a/b~1c");
    assert_eq!(path("Ctrl+F", None), "/a");
    assert_eq!(path("Ctrl+G", Some("b~1c")), "long value");
    assert_eq!(path("Ctrl+G", Some("n")), "2");
    let on_parent = panel_key(&mut document, "/a", &press("Ctrl+G", None, &[])).unwrap();
    assert_eq!(on_parent, Action::Answer(KeyAnswer::default()));
}

#[test]
fn alt_shift_ins_copies_the_selected_paths() {
    let mut document = json_document(DOC);
    let copied = |document: &mut Document, current, selected: &[&str]| {
        panel_key(
            document,
            "/list",
            &press("Alt+Shift+Ins", current, selected),
        )
        .unwrap()
    };
    assert_eq!(
        copied(&mut document, Some("0"), &["0", "1"]),
        Action::Clipboard("/list/0\n/list/1".to_string())
    );
    assert_eq!(
        copied(&mut document, Some("1"), &[]),
        Action::Clipboard("/list/1".to_string())
    );
    assert_eq!(
        copied(&mut document, None, &[]),
        Action::Clipboard("/list".to_string())
    );
}

#[test]
fn f3_on_the_parent_views_the_folder_whole() {
    let mut document = json_document(DOC);
    let viewed = panel_key(&mut document, "/a", &press("F3", None, &[])).unwrap();
    assert_eq!(
        viewed,
        Action::View {
            name: "a.json".to_string(),
            data: br#"{"b/c": "long value", "n": 2}"#.to_vec(),
            title: "doc.json:/a".to_string(),
        }
    );
    let root = panel_key(&mut document, "/", &press("F3", None, &[])).unwrap();
    let Action::View { name, data, .. } = root else {
        panic!("{root:?}");
    };
    assert_eq!(
        (name.as_str(), data.as_slice()),
        ("doc.json", DOC.as_bytes())
    );
    let on_file = panel_key(&mut document, "/a", &press("F3", Some("n"), &[])).unwrap();
    assert_eq!(
        on_file,
        Action::Answer(KeyAnswer::pass()),
        "the program's F3"
    );
    let mut document = xml_document("<r><a><b/></a></r>");
    let Action::View { name, .. } =
        panel_key(&mut document, "/r", &press("F3", None, &[])).unwrap()
    else {
        panic!("no view");
    };
    assert_eq!(name, "r.xml");
}

#[test]
fn alt_shift_f3_views_the_selection_together() {
    let mut document = json_document(DOC);
    let group = panel_key(
        &mut document,
        "/a",
        &press("Alt+Shift+F3", Some("n"), &["b~1c", "n"]),
    );
    let Action::View { name, data, title } = group.unwrap() else {
        panic!("no view");
    };
    assert_eq!(
        (name.as_str(), title.as_str()),
        ("doc.json.json", "doc.json:/a")
    );
    assert!(String::from_utf8(data).unwrap().contains("\"n\": 2"));
    let nothing = panel_key(&mut document, "/a", &press("Alt+Shift+F3", None, &[])).unwrap();
    assert_eq!(nothing, Action::Answer(KeyAnswer::default()));
}

#[test]
fn other_keys_are_the_programs() {
    let mut document = json_document(DOC);
    let answer = panel_key(&mut document, "/", &press("F5", Some("a"), &[])).unwrap();
    assert_eq!(answer, Action::Answer(KeyAnswer::pass()));
}
