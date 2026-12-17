use super::*;

fn software() -> Place {
    Place::new(Root::CurrentUser, r"Software\x")
}

fn key(name: &str) -> SubKey {
    SubKey {
        name: name.to_string(),
        written: None,
    }
}

fn value(name: &str) -> Value {
    Value {
        name: name.to_string(),
        kind: 1,
        data: Vec::new(),
    }
}

#[test]
fn a_key_and_its_folder_are_each_others() {
    assert_eq!(software().text(), r"HKEY_CURRENT_USER\Software\x");
    assert_eq!(software().folder(), "/HKEY_CURRENT_USER/Software/x");
    assert_eq!(
        folder("/HKEY_CURRENT_USER/Software/x"),
        Ok(Some(software()))
    );
    assert_eq!(folder("/hkcu/Software/x/"), Ok(Some(software())));
    assert_eq!(folder("/"), Ok(None));
    assert_eq!(folder("/nothing/x"), Err(NoRoot));
    let mime = Place::new(Root::ClassesRoot, r"MIME\text/html");
    assert_eq!(mime.folder(), "/HKEY_CLASSES_ROOT/MIME/text\u{2215}html");
    assert_eq!(folder(&mime.folder()), Ok(Some(mime)));
}

#[test]
fn a_keys_parent_and_name() {
    let root = Place::new(Root::CurrentUser, "");
    assert_eq!(software().parent(), Some((root.join("Software"), "x")));
    assert_eq!(
        root.join("Software").parent(),
        Some((root.clone(), "Software"))
    );
    assert_eq!(root.parent(), None);
    assert_eq!((root.name(), software().name()), ("HKEY_CURRENT_USER", "x"));
    assert_eq!(entry("/HKEY_CURRENT_USER/a"), ("/HKEY_CURRENT_USER", "a"));
    assert_eq!(entry("/HKEY_CURRENT_USER"), ("", "HKEY_CURRENT_USER"));
}

#[test]
fn a_key_holds_itself_and_those_under_it() {
    assert!(software().holds(&software()));
    assert!(software().holds(&Place::new(Root::CurrentUser, r"SOFTWARE\X\deep")));
    assert!(!software().holds(&Place::new(Root::CurrentUser, r"Software\xy")));
    assert!(!software().holds(&Place::new(Root::LocalMachine, r"Software\x")));
    assert!(Place::new(Root::CurrentUser, "").holds(&software()));
    let sign = Place::new(Root::CurrentUser, "\u{212A}");
    assert!(!sign.holds(&Place::new(Root::CurrentUser, "k")));
    let up: Vec<String> = software().up().map(|place| place.key).collect();
    assert_eq!(up, [r"Software\x", "Software", ""]);
}

#[test]
fn a_key_typed_or_pasted() {
    for text in [
        r"HKCU\Software\x",
        r" hkey_current_user\Software\x\ ",
        r"Computer\HKEY_CURRENT_USER\Software\x",
        r"[HKEY_CURRENT_USER\Software\x]",
        "\"HKCU\\Software\\x\"",
        r"\HKCU\Software\x",
    ] {
        assert_eq!(typed(text), Some(software()), "{text}");
    }
    assert_eq!(typed("HKLM"), Some(Place::new(Root::LocalMachine, "")));
    assert_eq!(typed(r"Software\x\HKCU"), None);
    assert_eq!(typed(""), None);
    // A blank is a part of a name as any.
    let blank = Some(Place::new(Root::CurrentUser, "Foo "));
    assert_eq!(typed("\"HKCU\\Foo \""), blank);
    assert_eq!(typed("[HKCU\\Foo ]"), blank);
    let inner = Some(Place::new(Root::CurrentUser, r"a \b"));
    assert_eq!(typed(r"HKCU\a \b"), inner);
}

#[test]
fn names_a_key_takes() {
    assert!(is_key_name("a/b c"));
    assert!(!is_key_name(""));
    assert!(!is_key_name(r"a\b"));
    assert!(is_key_name(&"a".repeat(255)));
    assert!(!is_key_name(&"a".repeat(256)));
    assert!(!is_key_name("a\0"));
    // The system counts UTF-16 units: a character past U+FFFF is two of them.
    assert!(is_key_name(&"\u{1F600}".repeat(127)));
    assert!(!is_key_name(&"\u{1F600}".repeat(128)));
}

#[test]
fn every_entry_is_shown_by_a_name_of_its_own_and_found_by_it() {
    let keys = [key("Same"), key("a/b")];
    let values = [
        value(""),
        value("same"),
        value(DEFAULT),
        value("plain"),
        value("c/d"),
    ];
    let (_, shown) = shown_names(&keys, &values);
    assert_eq!(
        shown,
        [
            "(Default)",
            "same (value)",
            "(Default) (value)",
            "plain",
            "c\u{2215}d"
        ]
    );
    for (value, shown) in values.iter().zip(&shown) {
        let found = find(shown, &keys, &values);
        assert_eq!(found, Some(Target::Value(value.name.clone())), "{shown}");
    }
    let found = |name: &str| find(name, &keys, &values);
    assert_eq!(found("SAME"), Some(Target::Key("Same".to_string())));
    assert_eq!(found("a\u{2215}b"), Some(Target::Key("a/b".to_string())));
    assert_eq!(found("none"), None);
}

/// Whatever the names are, no two entries are shown as one, and each is found by what it is shown as.
#[test]
fn names_that_would_be_shown_alike_are_told_apart() {
    let keys = ["a", "a/b", "a\u{2215}b", "a\u{2215}b (key)", "n\0", "k"].map(key);
    let values = [
        "a",
        "a (value)",
        "a/b",
        "v/w",
        "v\u{2215}w",
        r"x\y",
        "\u{212A}",
    ]
    .map(value);
    let (shown_keys, shown_values) = shown_names(&keys, &values);
    let expected = [
        "a",
        "a\u{2215}b",
        "a\u{2215}b (key)",
        "a\u{2215}b (key) (key)",
    ];
    assert_eq!(shown_keys[..4], expected);
    assert_eq!(shown_keys[4], "n\u{2400} (key)");
    assert_eq!(shown_values[..2], ["a (value) (value)", "a (value)"]);
    let all = shown_keys.iter().chain(&shown_values);
    let all: HashSet<String> = all.map(|name| name.to_lowercase()).collect();
    assert_eq!(all.len(), keys.len() + values.len());
    for (key, shown) in keys.iter().zip(&shown_keys) {
        let found = find(shown, &keys, &values);
        assert_eq!(found, Some(Target::Key(key.name.clone())), "{shown}");
    }
    for (value, shown) in values.iter().zip(&shown_values) {
        let found = find(shown, &keys, &values);
        assert_eq!(found, Some(Target::Value(value.name.clone())), "{shown}");
    }
    // A key shown with a mark is not gone into: its path would be read as another's.
    let path = format!("/HKEY_CURRENT_USER/{}", shown_keys[2]);
    assert_eq!(folder(&path).unwrap().unwrap().key, "a/b (key)");
}

#[test]
fn only_odd_names_need_the_whole_listing() {
    for name in [
        "(default)",
        "a\u{2215}b",
        "same (value)",
        "same (key)",
        r"a\b",
        "a\u{2400}",
    ] {
        assert!(needs_listing(name), "{name}");
    }
    assert!(!needs_listing("plain"));
}

#[test]
fn a_files_name_a_disk_takes() {
    assert_eq!(file_name(r#"a\b/c:d*e?f"g<h>i|j"#), "a_b_c_d_e_f_g_h_i_j");
    assert_eq!(file_name("dots. ."), "dots");
    assert_eq!(file_name("..."), "_");
    assert_eq!(file_name("  lead.x"), "lead.x");
    assert_eq!(file_name("tab\there"), "tab_here");
}
