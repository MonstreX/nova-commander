use super::*;

/// The keys of a language file (`Key="Text"` lines).
fn file_keys(file: &str) -> Vec<String> {
    file.lines()
        .map(str::trim)
        .filter(|line| line.starts_with(|ch: char| ch.is_ascii_alphabetic()))
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            let value = value.trim();
            (value.starts_with('"') && value.ends_with('"') && value.len() > 1)
                .then(|| key.trim().to_string())
        })
        .collect()
}

/// The file's texts by key, as written (FAR's escapes kept: they hold no braces).
fn file_texts(file: &str) -> BTreeMap<String, String> {
    (file.lines().map(str::trim))
        .filter(|line| line.starts_with(|ch: char| ch.is_ascii_alphabetic()))
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
            Some((key.trim().to_string(), value.to_string()))
        })
        .collect()
}

/// A text's places as `fill` fills them (`{}`, `{0}`, ...; `{{` and `}}` are braces), sorted.
fn places(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        let after = &rest[at + 1..];
        if after.starts_with(&rest[at..=at]) {
            rest = &after[1..];
            continue;
        }
        if rest[at..].starts_with('{')
            && let Some(end) = after.find('}')
        {
            found.push(after[..end].to_string());
            rest = &after[end + 1..];
            continue;
        }
        rest = after;
    }
    found.sort();
    found
}

#[test]
fn a_texts_places_are_its_filled_ones() {
    assert_eq!(places("Copy {0} to {1}, {{x}} {}"), ["", "0", "1"]);
    assert!(places("no {{places}} here").is_empty());
}

#[test]
fn the_codes_texts_are_its_msg_calls_with_their_escapes() {
    let source = concat!(
        "//! `msg!(Doc, \"Not a text\")`\n",
        "const A: Msg = msg!(CopyTitle, \"Copy\");\n",
        "    // msg!(Commented, \"No\")\n",
        "let b = (msg!( Quoted , \"Say \\\"hi\\\"\\n\\tC:\\\\ \\u{2026}\"), msg!(Second, \"Two\"));\n",
        "let c = msg!(\n    Long,\n    \"One \\\n     line\",\n);\n",
        "let d = msg!(Hex, \"\\x41B\"); // msg!(After, \"No\")\n",
        "let e = (\"// in a string\", msg!(Kept, \"Yes\"));\n",
    );
    let texts = texts_of(source).unwrap();
    assert_eq!(
        texts,
        [
            ("CopyTitle".to_string(), "Copy".to_string()),
            (
                "Quoted".to_string(),
                "Say \"hi\"\n\tC:\\ \u{2026}".to_string()
            ),
            ("Second".to_string(), "Two".to_string()),
            ("Long".to_string(), "One line".to_string()),
            ("Hex".to_string(), "AB".to_string()),
            ("Kept".to_string(), "Yes".to_string()),
        ]
    );
}

#[test]
fn a_msg_the_scan_cannot_read_is_an_error_not_a_text_missed() {
    let error = texts_of("let a = msg!(Raw, r\"text\");").unwrap_err();
    assert!(error.contains("msg!(Raw"), "{error}");
    assert!(texts_of("let a = msg!(1Key, \"x\");").is_err());
}

#[test]
fn a_key_names_one_text() {
    let temp = std::env::temp_dir().join(format!("xtask-lng-{}", std::process::id()));
    std::fs::create_dir_all(temp.join("inner")).unwrap();
    std::fs::write(
        temp.join("a.rs"),
        "msg!(Same, \"One\"); msg!(Same, \"One\");",
    )
    .unwrap();
    std::fs::write(temp.join("inner").join("b.rs"), "msg!(Other, \"Two\");").unwrap();
    std::fs::write(temp.join("notes.txt"), "msg!(NotRust, \"x\");").unwrap();
    let texts = code_texts(&temp).unwrap();
    assert_eq!(texts.keys().collect::<Vec<_>>(), ["Other", "Same"]);
    std::fs::write(temp.join("inner").join("c.rs"), "msg!(Same, \"Else\");").unwrap();
    let error = code_texts(&temp).unwrap_err();
    std::fs::remove_dir_all(&temp).unwrap();
    assert!(error.contains("Same"), "{error}");
}

#[test]
fn the_english_file_is_fars_format_read_back_by_key() {
    let texts = BTreeMap::from([
        ("B".to_string(), "Tab\there \"q\" C:\\".to_string()),
        ("A".to_string(), "Line\nbreak".to_string()),
    ]);
    let file = english_file(&texts, ENGLISH_FILE);
    assert!(file.starts_with("\u{feff}.Language=English,English\n"));
    assert!(
        file.ends_with("A=\"Line\\nbreak\"\nB=\"Tab\\there \\\"q\\\" C:\\\\\"\n"),
        "{file}"
    );
    assert_eq!(file_keys(&file), ["A", "B"]);
}

/// A Russian file against its code's texts: FAR's header, every key of the code, no other, none twice,
/// each with the English's places (`fill` leaves a place it has no argument for as written, L4).
fn check_russian(code: &BTreeMap<String, String>, path: &std::path::Path) -> Result<(), String> {
    let file =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if !(file.trim_start_matches('\u{feff}')).starts_with(".Language=Russian,") {
        return Err(format!("{}: no header", path.display()));
    }
    let keys = file_keys(&file);
    let missing: Vec<&String> = code.keys().filter(|key| !keys.contains(key)).collect();
    let unknown: Vec<&String> = keys.iter().filter(|key| !code.contains_key(*key)).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    sorted.dedup();
    if !missing.is_empty() || !unknown.is_empty() || sorted.len() != keys.len() {
        return Err(format!(
            "{}: no Russian for {missing:?}; keys the code has not: {unknown:?}; {} key(s) given twice",
            path.display(),
            keys.len() - sorted.len()
        ));
    }
    let russian = file_texts(&file);
    let other: Vec<&String> = (code.iter())
        .filter(|(key, english)| {
            russian
                .get(*key)
                .is_some_and(|text| places(text) != places(english))
        })
        .map(|(key, _)| key)
        .collect();
    if !other.is_empty() {
        return Err(format!(
            "{}: places not the English's in {other:?}",
            path.display()
        ));
    }
    Ok(())
}

/// The program's Russian file gives every text of its code and no key the code does not have
/// (ADR-0033): a text added in English without its Russian fails here.
#[test]
fn the_russian_file_has_the_codes_keys_and_no_other() {
    let root = crate::workspace_root().unwrap();
    let code = code_texts(&root.join("src")).unwrap();
    let path = LANGUAGES_DIR
        .iter()
        .fold(root.clone(), |path, part| path.join(part))
        .join("NovaRus.lng");
    check_russian(&code, &path).unwrap();
}

/// Each plugin with texts has its Russian file (`plugins\<name>\lang\<Name>Rus.lng`, ADR-0033 L3)
/// with its code's keys and no other; one without texts has none.
#[test]
fn each_plugins_russian_file_has_its_codes_keys_and_no_other() {
    let root = crate::workspace_root().unwrap();
    let mut failures = Vec::new();
    for entry in std::fs::read_dir(root.join("plugins")).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let code = code_texts(&entry.path().join("src")).unwrap();
        let path = (entry.path().join(PLUGIN_LANGUAGES_DIR)).join(plugin_file(&name, "Rus"));
        if code.is_empty() {
            if path.exists() {
                failures.push(format!("{name}: a Russian file for no texts"));
            }
        } else if let Err(error) = check_russian(&code, &path) {
            failures.push(error);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_plugins_file_is_named_after_its_folder() {
    assert_eq!(plugin_file("align", "Eng"), "AlignEng.lng");
    assert_eq!(plugin_file("tmppanel", "Rus"), "TmppanelRus.lng");
    let file = english_file(&BTreeMap::new(), "AlignEng.lng");
    assert!(file.contains("`AlignEng.lng.custom`"), "{file}");
}
