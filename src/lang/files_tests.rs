use super::*;

#[test]
fn texts_are_read_by_key_with_fars_escapes_and_labels() {
    let file = "\u{feff}.Language=Russian,Russian (Русский)\r\n\
        // a comment\r\n\
        \r\n\
        CopyTitle=\"Копирование\"\r\n\
        Spaced = \"With  spaces\" \r\n\
        Escaped=\"a\\\\b \\\"q\\\" \"\"two\"\" \\n\\t\\r\\b \\x\"\r\n\
        //[Labelled]\r\n\
        \"FAR's way\"\r\n\
        \"Without a key\"\r\n\
        Broken=\"no end\r\n\
        =\"no key\"\r\n";
    let texts = by_key(file);
    assert_eq!(texts["CopyTitle"], "Копирование");
    assert_eq!(texts["Spaced"], "With  spaces");
    assert_eq!(texts["Escaped"], "a\\b \"q\" \"two\" \n\t\r\u{8} \\x");
    assert_eq!(texts["Labelled"], "FAR's way");
    assert_eq!(texts.len(), 4, "{texts:?}");
}

#[test]
fn the_header_names_the_language_before_the_first_text() {
    assert_eq!(
        header(".Language=Russian,Russian (Русский)\n\"x\""),
        Some(("Russian".to_string(), "Russian (Русский)".to_string()))
    );
    assert_eq!(
        header("// note\n.LANGUAGE = English\n"),
        Some(("English".to_string(), "English".to_string())),
        "any case, no description: the name"
    );
    assert_eq!(
        header("\"Text\"\n.Language=Late,Late"),
        None,
        "after a text"
    );
    assert_eq!(header(".Language=,Nameless"), None);
    assert_eq!(header(".Lang"), None);
}

/// The program's folder with `files` (name, content) and an empty settings folder beside it.
fn place_with(files: &[(&str, &str)]) -> (tempfile::TempDir, Place) {
    let temp = tempfile::tempdir().unwrap();
    let place = Place {
        program: temp.path().join("program"),
        settings: temp.path().join("settings"),
    };
    std::fs::create_dir_all(&place.program).unwrap();
    std::fs::create_dir_all(&place.settings).unwrap();
    for (name, content) in files {
        std::fs::write(place.program.join(name), content).unwrap();
    }
    (temp, place)
}

#[test]
fn the_languages_are_the_files_with_a_header_english_always() {
    let (_temp, place) = place_with(&[
        (
            "NovaRus.lng",
            ".Language=Russian,Russian (Русский)\nA=\"Б\"",
        ),
        ("NovaGer.LNG", ".Language=German,Deutsch\n"),
        ("NovaRus2.lng", ".Language=russian,Again\n"),
        ("Broken.lng", "\"no header\""),
        ("notes.txt", ".Language=Notes,Notes"),
    ]);
    let names: Vec<String> = (languages(&place.program).into_iter())
        .map(|language| language.name)
        .collect();
    assert_eq!(names, ["English", "German", "Russian"]);
    let english = &languages(&place.program)[0];
    assert_eq!(english.file, None, "no file: the code's");
}

#[test]
fn a_custom_file_puts_its_texts_over_the_languages_the_settings_last() {
    let (_temp, place) = place_with(&[
        (
            "NovaRus.lng",
            ".Language=Russian,Russian\nA=\"файл\"\nB=\"файл\"\nC=\"файл\"",
        ),
        ("NovaRus.lng.custom", "B=\"рядом\"\nC=\"рядом\""),
    ]);
    std::fs::write(place.settings.join("NovaRus.lng.custom"), "C=\"настройки\"").unwrap();
    let texts = texts(&place, "Russian", Some(ENGLISH_FILE))
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            texts["A"].as_str(),
            texts["B"].as_str(),
            texts["C"].as_str()
        ),
        ("файл", "рядом", "настройки")
    );
}

#[test]
fn english_is_the_codes_but_for_its_custom_file() {
    let (_temp, place) = place_with(&[("NovaEng.lng", ".Language=English,English\nA=\"Old\"")]);
    assert_eq!(
        texts(&place, "English", Some(ENGLISH_FILE)).unwrap(),
        None,
        "never read back"
    );
    assert_eq!(
        texts(&place, "Klingon", Some(ENGLISH_FILE)).unwrap(),
        None,
        "unknown: English"
    );
    std::fs::write(place.settings.join("NovaEng.lng.custom"), "A=\"Mine\"").unwrap();
    let texts = texts(&place, "Klingon", Some(ENGLISH_FILE))
        .unwrap()
        .unwrap();
    assert_eq!(texts["A"], "Mine");
}

#[test]
fn english_with_no_file_takes_its_custom_file_by_the_english_name() {
    let (_temp, place) = place_with(&[]);
    std::fs::write(place.program.join("NovaEng.lng.custom"), "A=\"Beside\"").unwrap();
    assert_eq!(
        texts(&place, "English", Some(ENGLISH_FILE))
            .unwrap()
            .unwrap()["A"],
        "Beside"
    );
}

#[test]
fn a_plugins_folder_takes_its_own_files_never_the_programs_english_custom() {
    let (_temp, place) = place_with(&[
        (
            "AlignEng.lng",
            ".Language=English,English\nAlignTitle=\"Align block\"",
        ),
        (
            "AlignRus.lng",
            ".Language=Russian,Russian\nAlignTitle=\"Выровнять блок\"",
        ),
    ]);
    std::fs::write(
        place.settings.join("NovaEng.lng.custom"),
        "AlignTitle=\"No\"",
    )
    .unwrap();
    assert_eq!(texts(&place, "English", None).unwrap(), None);
    assert_eq!(
        texts(&place, "Russian", None).unwrap().unwrap()["AlignTitle"],
        "Выровнять блок"
    );
    std::fs::write(
        place.settings.join("AlignEng.lng.custom"),
        "AlignTitle=\"Mine\"",
    )
    .unwrap();
    assert_eq!(
        texts(&place, "German", None).unwrap().unwrap()["AlignTitle"],
        "Mine",
        "a language it has not: English, its own custom"
    );
    let (_temp, bare) = place_with(&[]);
    std::fs::write(bare.settings.join("NovaEng.lng.custom"), "A=\"No\"").unwrap();
    assert_eq!(
        texts(&bare, "English", None).unwrap(),
        None,
        "no files at all"
    );
}
