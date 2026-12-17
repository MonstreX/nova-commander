use super::*;

fn parsed(text: &str) -> Result<Tree, Failure> {
    parse(Source::Memory(text.as_bytes().to_vec()), &mut |_| true)
}

fn tree(text: &str) -> Tree {
    match parsed(text) {
        Ok(tree) => tree,
        Err(failure) => panic!("{text}: {failure:?}"),
    }
}

/// The names under the folder `path` with their kinds and sizes.
fn listed(tree: &Tree, path: &str) -> Vec<(String, Kind, u64)> {
    let folder = tree.find(path).unwrap();
    (tree.nodes[folder].children.iter())
        .map(|&child| {
            let node = &tree.nodes[child];
            (node.name.clone(), node.kind, node.size)
        })
        .collect()
}

fn raw<'a>(text: &'a str, tree: &Tree, path: &str) -> &'a str {
    let node = &tree.nodes[tree.find(path).unwrap()];
    &text[node.start as usize..node.end as usize]
}

/// Where it failed and why.
fn bad(text: &str) -> (u64, &'static str) {
    match parsed(text) {
        Err(Failure::Bad { offset, what }) => (offset, what.key()),
        other => panic!("{text}: {other:?}"),
    }
}

#[test]
fn objects_and_arrays_are_folders_values_their_files() {
    let text = r#"{"name": "Ann", "age": 41, "ok": true, "none": null,
        "tags": ["a", "b"], "home": {"city": "Kyiv"}}"#;
    let tree = tree(text);
    let own = |name: &str, kind, size| (name.to_string(), kind, size);
    assert_eq!(
        listed(&tree, "/"),
        [
            own("name", Kind::Str, 3),
            own("age", Kind::Plain, 2),
            own("ok", Kind::Plain, 4),
            own("none", Kind::Plain, 4),
            own("tags", Kind::Array, 10),
            own("home", Kind::Object, 16),
        ]
    );
    assert_eq!(
        listed(&tree, "/tags"),
        [own("0", Kind::Str, 1), own("1", Kind::Str, 1)]
    );
    assert_eq!(raw(text, &tree, "/tags"), r#"["a", "b"]"#);
    assert_eq!(raw(text, &tree, "/home"), r#"{"city": "Kyiv"}"#);
    assert_eq!(raw(text, &tree, "/home/city"), r#""Kyiv""#);
    assert_eq!(raw(text, &tree, "/age"), "41");
    assert_eq!(
        (tree.nodes[0].start, tree.nodes[0].end),
        (0, text.len() as u64)
    );
}

#[test]
fn comments_and_trailing_commas_are_taken_as_json_browser_takes_them() {
    let text = "\u{feff}// head\n{ /* one */ \"a\": [1, 2, ], // after\n \"b\": {}, }\n/* tail */";
    let tree = tree(text);
    let names: Vec<_> = listed(&tree, "/")
        .into_iter()
        .map(|(name, ..)| name)
        .collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(listed(&tree, "/a").len(), 2);
    assert_eq!(raw(text, &tree, "/a"), "[1, 2, ]");
    assert!(listed(&tree, "/b").is_empty());
}

#[test]
fn a_string_counts_its_bytes_unescaped() {
    let text = r#"["a\"b", "\u00e9\n", "\ud83d\ude00", "x\/y", "\\"]"#;
    let tree = tree(text);
    let sizes: Vec<u64> = listed(&tree, "/")
        .into_iter()
        .map(|(.., size)| size)
        .collect();
    assert_eq!(sizes, [3, 3, 4, 3, 1]);
    for (index, value) in ["a\"b", "é\n", "😀", "x/y", "\\"].iter().enumerate() {
        let path = format!("/{index}");
        let unescaped = unescape(raw(text, &tree, &path).as_bytes());
        assert_eq!(unescaped, value.as_bytes(), "{path}");
    }
    assert_eq!(unescape(br#""cut \u00"#), b"cut ", "a cut escape ends it");
}

/// Half a surrogate pair, or a pair whose second half is none, is the replacement character.
#[test]
fn a_broken_surrogate_pair_is_replaced() {
    let text = r#"["\ud83dx", "\ud83d\ue000", "\udc00x"]"#;
    let tree = tree(text);
    let replaced = ["\u{FFFD}x", "\u{FFFD}", "\u{FFFD}x"];
    for (index, value) in replaced.iter().enumerate() {
        let path = format!("/{index}");
        let node = &tree.nodes[tree.find(&path).unwrap()];
        let unescaped = unescape(raw(text, &tree, &path).as_bytes());
        assert_eq!(unescaped, value.as_bytes(), "{path}");
        assert_eq!(node.size, value.len() as u64, "{path}");
    }
    // After a first half another escape must be the second half, as RapidJSON has it.
    assert_eq!(bad(r#"["\ud83d\n"]"#), (10, "ParseBadEscape"));
}

#[test]
fn numbers_and_literals_as_json_has_them() {
    let tree = tree("[false, -1.5e+3, .5, 1E2]");
    assert_eq!(listed(&tree, "/").len(), 4);
    for value in ["e5", "x1", "nul", "nulls", "falsefalse"] {
        assert_eq!(
            bad(&format!("[{value}]")),
            (1, "ParseInvalidValue"),
            "{value}"
        );
    }
}

#[test]
fn keys_become_names_a_pointer_can_use() {
    let tree = tree(r#"{"a/b": 1, "~": 2, "": 3, "..": 4, "x": 5, "x": 6}"#);
    let names: Vec<_> = listed(&tree, "/")
        .into_iter()
        .map(|(name, ..)| name)
        .collect();
    assert_eq!(names, ["a~1b", "~0", "\"\"", "\"..\"", "x", "x (2)"]);
}

#[test]
fn deep_nesting_needs_no_stack_of_calls() {
    let depth = 100_000;
    let text = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
    let tree = tree(&text);
    assert_eq!(tree.nodes.len(), depth);
}

#[test]
fn a_document_of_one_value_is_no_panel() {
    assert!(matches!(parsed("42"), Err(Failure::NoFolder)));
    assert!(matches!(parsed("  \"text\""), Err(Failure::NoFolder)));
}

#[test]
fn failures_of_the_structure_tell_where_and_what() {
    assert_eq!(bad(""), (0, "ParseEmpty"));
    assert_eq!(bad("  // only\n"), (10, "ParseEmpty"));
    assert_eq!(bad("{} 1"), (3, "ParseRootNotSingular"));
    assert_eq!(bad("{1: 2}"), (1, "ParseMissName"));
    assert_eq!(bad(r#"{"a" 2}"#), (5, "ParseMissColon"));
    assert_eq!(bad(r#"{"a": 1 "b": 2}"#), (8, "ParseMissCommaObject"));
    assert_eq!(bad("[1 2]"), (3, "ParseMissCommaArray"));
}

#[test]
fn failures_of_a_value_tell_where_and_what() {
    assert_eq!(bad("[tru]"), (1, "ParseInvalidValue"));
    assert_eq!(bad("[-]"), (1, "ParseInvalidValue"));
    assert_eq!(bad("[1,"), (3, "ParseInvalidValue"));
    assert_eq!(bad(r#"["\x"]"#), (4, "ParseBadEscape"));
    assert_eq!(bad(r#"["\u12g4"]"#), (7, "ParseBadHex"));
    assert_eq!(bad(r#"["open"#), (6, "ParseMissQuote"));
    assert_eq!(bad("[1] /* open"), (11, "ParseBadComment"));
    assert_eq!(bad("[1] /x"), (6, "ParseInvalidValue"));
}

#[test]
fn the_parse_tells_how_far_it_got_and_stops_when_asked() {
    let text = format!("[{}0]", "0,".repeat(1 << 20));
    let mut told = Vec::new();
    let mut tick = |done| {
        told.push(done);
        true
    };
    assert!(parse(Source::Memory(text.clone().into_bytes()), &mut tick).is_ok());
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told.iter().all(|&done| done >= 1 << 20));
    let stopped = parse(Source::Memory(text.into_bytes()), &mut |_| false);
    assert!(matches!(stopped, Err(Failure::Stopped)));
}

#[test]
fn a_file_is_read_as_memory_is() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("doc.json");
    std::fs::write(&path, r#"{"a": [1, {"b": "c"}]}"#).unwrap();
    let tree = parse(Source::File(path), &mut |_| true).unwrap();
    assert_eq!(
        tree.find("/a/1/b").map(|node| tree.nodes[node].size),
        Some(1)
    );
}
