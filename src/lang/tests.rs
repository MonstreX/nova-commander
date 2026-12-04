use super::*;

const TITLE: Msg = msg!(LangTitle, "Main language");

/// A folder with a Russian file giving `LangTitle`, and a `.custom` for it beside the settings.
fn russian_place() -> (tempfile::TempDir, Place) {
    let temp = tempfile::tempdir().unwrap();
    let program = temp.path().join("program");
    let settings = temp.path().join("settings");
    std::fs::create_dir_all(&program).unwrap();
    std::fs::create_dir_all(&settings).unwrap();
    std::fs::write(
        program.join("NovaRus.lng"),
        "\u{feff}.Language=Russian,Russian (Русский)\r\n\r\nLangTitle=\"Основной язык\"\r\nHelpLangTitle=\"Язык помощи\"\r\n",
    )
    .unwrap();
    (temp, Place { program, settings })
}

#[test]
fn a_text_is_its_english_until_a_language_gives_its_key() {
    assert_eq!(TITLE.key(), "LangTitle");
    assert_eq!(TITLE.text(), "Main language");
    assert_eq!(&*TITLE, "Main language", "as a str");
    assert_eq!(format!("[{TITLE}]"), "[Main language]");
    assert_eq!(
        format!("[{TITLE:<15}]"),
        "[Main language  ]",
        "a width kept"
    );
    assert_eq!(String::from(TITLE), "Main language");

    let (_temp, place) = russian_place();
    let chosen = start("Russian", "", place);
    assert_eq!(chosen.main, "Russian");
    assert_eq!(chosen.help, "English", "none named: the first start's");
    assert_eq!(TITLE.text(), "Основной язык");
    assert_eq!(
        Msg::new("NotInTheFile", "Kept English").text(),
        "Kept English",
        "a key the language has not: its English (FAR's fallback)"
    );

    choose_main("English").unwrap();
    assert_eq!(TITLE.text(), "Main language", "at once, back");
    choose_main("russian").unwrap();
    assert_eq!(
        TITLE.text(),
        "Основной язык",
        "names in any case, read once"
    );
    assert_eq!(super::chosen().main, "russian");
}

#[test]
fn a_first_start_is_english_as_fars_whatever_languages_the_program_has() {
    assert_eq!(FIRST_LANGUAGE, ENGLISH);

    let (_temp, place) = russian_place();
    let chosen = start(" ", "", place);
    assert_eq!(
        (chosen.main.as_str(), chosen.help.as_str()),
        (ENGLISH, ENGLISH),
        "a Russian file beside the program is not taken unasked"
    );
    assert_eq!(TITLE.text(), "Main language");
    assert_eq!(take_start_error(), None, "nothing to tell");
}

#[test]
fn a_first_start_names_english_for_whichever_language_is_not_named() {
    let (_temp, place) = russian_place();
    let chosen = start("", "Russian", place.clone());
    assert_eq!(chosen.main, ENGLISH, "the interface's not named");
    assert_eq!(chosen.help, "Russian", "the help's kept");
    assert_eq!(TITLE.text(), "Main language");

    let chosen = start("Russian", " ", place.clone());
    assert_eq!(chosen.main, "Russian", "the interface's kept");
    assert_eq!(chosen.help, ENGLISH, "the help's not named");
    assert_eq!(TITLE.text(), "Основной язык");
    assert_eq!(take_start_error(), None);

    let chosen = start("\t", "\t", place);
    assert_eq!(
        (chosen.main.as_str(), chosen.help.as_str()),
        (ENGLISH, ENGLISH),
        "blanks name none"
    );
    assert_eq!(TITLE.text(), "Main language");
}

#[test]
fn the_settings_language_wins_over_the_users_and_a_lost_file_shows_english() {
    let (_temp, place) = russian_place();
    let chosen = start("English", "Russian", place.clone());
    assert_eq!(
        (chosen.main.as_str(), chosen.help.as_str()),
        (ENGLISH, "Russian")
    );
    assert_eq!(TITLE.text(), "Main language");

    let chosen = start("German", "German", place);
    assert_eq!(chosen.main, "German", "the name kept for the settings");
    assert_eq!(TITLE.text(), "Main language", "no German file: English");
    assert!(
        take_start_error().is_some_and(|error| error.contains("German")),
        "the reason told"
    );
    assert_eq!(take_start_error(), None, "once");

    // A first start with no language files at all: English, nothing to tell.
    let (_bare, mut bare_place) = russian_place();
    bare_place.program = bare_place.settings.clone();
    let chosen = start("", "", bare_place);
    assert_eq!(chosen.main, "English", "a copy without its language files");
    assert_eq!(take_start_error(), None);
}

#[test]
fn a_language_is_read_once_and_kept_for_the_programs_life() {
    let (_temp, place) = russian_place();
    start("Russian", "Russian", place.clone());
    let shown = TITLE.text();
    std::fs::remove_file(place.program.join("NovaRus.lng")).unwrap();
    choose_main("English").unwrap();
    choose_main("Russian").unwrap();
    assert_eq!(TITLE.text(), "Основной язык", "not read again");
    assert_eq!(shown, "Основной язык", "a text handed out stays valid");
}

#[test]
fn fill_puts_the_arguments_in_their_places_in_the_languages_order() {
    let one: &dyn fmt::Display = &"one";
    let two: &dyn fmt::Display = &2;
    assert_eq!(fill("{0} and {1}", &[one, two]), "one and 2");
    assert_eq!(fill("{1}, then {0}", &[one, two]), "2, then one");
    assert_eq!(fill("{{0}} is {0}", &[one]), "{0} is one");
    assert_eq!(
        fill("{} then {}", &[one, two]),
        "one then 2",
        "FAR's places in turn"
    );
    assert_eq!(
        fill("{2} {x} {", &[one]),
        "{2} {x} {",
        "no argument: left as written"
    );
    assert_eq!(
        Msg::new("CopyFiles", "Copy {0} files to {1}").fill(&[&3, &"D:\\"]),
        "Copy 3 files to D:\\"
    );
}

/// The copy prompt's "items" ending: a language's by FAR's rule (`copy.cpp`), English by its own
/// ("21 items", FAR's English "21 item" being a slip; L4).
#[test]
fn items_take_fars_endings_by_their_count() {
    let counts = [1, 2, 4, 5, 11, 12, 21, 22, 25, 101, 111];
    let endings: Vec<&str> = counts.map(items_ending).to_vec();
    assert_eq!(
        endings,
        ["", "s", "s", "s", "s", "s", "s", "s", "s", "s", "s"]
    );
    let (_temp, place) = russian_place();
    std::fs::write(
        place.program.join("NovaRus.lng"),
        ".Language=Russian,Russian\nCMLItems0=\"\"\nCMLItemsA=\"а\"\nCMLItemsS=\"ов\"\n",
    )
    .unwrap();
    start("Russian", "Russian", place);
    let endings: Vec<&str> = counts.map(items_ending).to_vec();
    assert_eq!(
        endings,
        ["", "а", "а", "ов", "ов", "ов", "", "а", "ов", "", "ов"],
        "FAR's rule"
    );
}

#[test]
fn a_counted_sentence_takes_its_form_and_the_count() {
    let forms = [
        Msg::new("TestOne", "{0} task"),
        Msg::new("TestFew", "{0} tasks (few)"),
        Msg::new("TestMany", "{0} tasks"),
    ];
    let (_temp, place) = russian_place();
    std::fs::write(
        place.program.join("NovaRus.lng"),
        ".Language=Russian,Russian\nTestOne=\"{0} задача\"\nTestFew=\"{0} задачи\"\nTestMany=\"{0} задач\"\n",
    )
    .unwrap();
    start("Russian", "Russian", place);
    let shown: Vec<String> = [1, 3, 5, 12, 21]
        .map(|count| counted(count, forms))
        .to_vec();
    assert_eq!(
        shown,
        ["1 задача", "3 задачи", "5 задач", "12 задач", "21 задача"],
        "FAR's rule"
    );
    choose_main("English").unwrap();
    let shown: Vec<String> = [1, 3, 21].map(|count| counted(count, forms)).to_vec();
    assert_eq!(
        shown,
        ["1 task", "3 tasks", "21 tasks"],
        "English's own (L4)"
    );
}

#[test]
fn the_languages_menu_lists_the_files_found_and_english() {
    let (_temp, place) = russian_place();
    start("English", "English", place);
    let names: Vec<(String, String)> = (interface_languages().into_iter())
        .map(|language| (language.name, language.description))
        .collect();
    assert_eq!(
        names,
        [
            ("English".to_string(), "English".to_string()),
            ("Russian".to_string(), "Russian (Русский)".to_string())
        ]
    );
    assert!(
        program_folder().join("NovaRus.lng").is_file(),
        "the folder the help files are looked for in too (ADR-0034)"
    );
}
