use super::line::{shown_len, spans};
use super::*;

fn file(body: &str) -> HelpFile {
    HelpFile::parse(&format!(
        ".Language=English,English\n.Options CtrlStartPosChar=^<wrap>\n\n{body}"
    ))
    .expect("a header")
}

fn page(body: &str, topic: &str, width: usize) -> Page {
    file(body).page(topic, width).expect("the topic")
}

#[test]
fn a_highlight_ending_a_line_and_one_starting_the_next_join_with_one_blank() {
    for (body, joined) in [
        ("Use the #fast#\n#find# here.", " Use the fast find here."),
        (
            "использовать операцию #быстрого#\n#поиска#. Для этого",
            " использовать операцию быстрого поиска. Для этого",
        ),
    ] {
        let shown = page(&format!("@T\n$ #T#\n {body}\n"), "T", 60);
        let rows: Vec<String> = (shown.rows().iter())
            .map(|row| row.spans.iter().map(|span| span.text.as_str()).collect())
            .collect();
        assert_eq!(rows.last().map(String::as_str), Some(joined));
    }
}

#[test]
fn the_header_gives_the_language_and_its_options() {
    let text = "\u{feff}.Language=Russian,Russian (Русский)\n.Options TabSize=4\n\
                .Options CtrlColorChar=\\\n.PluginContents=Align\n@Contents\n";
    let file = HelpFile::parse(text).expect("a header");
    assert_eq!(
        (file.language.as_str(), file.description.as_str()),
        ("Russian", "Russian (Русский)")
    );
    assert_eq!(file.plugin_contents.as_deref(), Some("Align"));
    assert_eq!(file.options.tab_size, 4);
    assert_eq!(file.options.color_char, Some('\\'));
    assert_eq!(
        HelpFile::parse("@Contents\n text"),
        None,
        "no header: no file"
    );
}

#[test]
fn topics_are_found_by_name_and_alias_in_any_case() {
    let file = file("@Panel.Left=PanelCmdSort\n@Contents\n x\n@PanelCmdSort\n y\n@-\n@+\n");
    assert_eq!(file.topics(), ["Contents", "PanelCmdSort"]);
    assert!(file.has_topic("panelcmdsort"));
    assert!(file.has_topic("Panel.Left"), "the alias's topic");
    assert!(!file.has_topic("Nothing"));
    let shown = file.page("panel.left", 40).expect("through the alias");
    assert_eq!(shown.lines, [" y"]);
}

#[test]
fn the_title_stays_on_top_and_paragraphs_wrap_at_the_width() {
    let shown = page(
        "@T\n$ #Title#\n one two three four five six\nseven\n Next para\n@Other\n z\n",
        "T",
        20,
    );
    assert_eq!(shown.fixed, 1);
    assert_eq!(
        shown.lines,
        [
            " #Title#",
            " one two three four",
            " five six seven",
            " Next para",
            ""
        ],
        "the next topic ends the paragraph as an empty line does (FAR's)"
    );
}

#[test]
fn an_empty_line_ends_a_paragraph_and_stays() {
    let shown = page("@T\n a b\nc\n\n d\n", "T", 40);
    assert_eq!(shown.lines, [" a b c", "", " d"]);
}

#[test]
fn a_paragraphs_next_lines_start_at_its_wrap_mark() {
    let shown = page("@T\n - ^<wrap>alpha beta gamma delta epsilon\n", "T", 20);
    assert_eq!(shown.lines, [" - alpha beta gamma", "   delta epsilon"]);
}

#[test]
fn a_links_text_is_never_cut() {
    let shown = page("@T\n see ~the long link~@X@ ok\n", "T", 12);
    assert_eq!(shown.lines, [" see", " ~the long link~@X@ ok"]);
}

#[test]
fn a_highlight_cut_by_a_wrap_goes_on() {
    let shown = page("@T\n #aaa bbb ccc ddd#\n", "T", 12);
    assert_eq!(shown.lines, [" #aaa bbb", "# ccc ddd#"]);
    let rows = shown.rows();
    assert_eq!(rows[1].spans[0].style, Style::Highlight);
    assert_eq!(rows[1].spans[0].text, " ccc ddd");
}

#[test]
fn formatting_off_keeps_the_lines_and_a_rule_crosses_the_width() {
    let shown = page("@T\n@-\n a\nb   c\n@+\n@=\n", "T", 6);
    assert_eq!(shown.lines, [" a", "b   c", " ──── "]);
}

#[test]
fn tabs_go_to_their_stops() {
    let shown = page("@T\n@-\na\tb\n", "T", 40);
    assert_eq!(shown.lines, ["a       b"]);
}

#[test]
fn a_lines_pieces_highlight_link_escapes_and_colours() {
    let mut color = None;
    let found = spans(" #key# ~text~@To@@pic@ a~~b##c@@d", None, &mut color);
    let pieces: Vec<(&str, Style, Option<&str>)> = (found.iter())
        .map(|span| (span.text.as_str(), span.style, span.topic.as_deref()))
        .collect();
    assert_eq!(
        pieces,
        [
            (" ", Style::Text, None),
            ("key", Style::Highlight, None),
            (" ", Style::Text, None),
            ("text", Style::Link, Some("To@pic")),
            (" a~b#c@d", Style::Text, None),
        ]
    );
    assert_eq!(shown_len(" #key# ~text~@To@@pic@", None), 9);
    let found = spans("a\\1Eb\\-c\\\\", Some('\\'), &mut color);
    let styles: Vec<(&str, Style)> = (found.iter())
        .map(|span| (span.text.as_str(), span.style))
        .collect();
    assert_eq!(
        styles,
        [
            ("a", Style::Text),
            ("b", Style::Color(0x1E)),
            ("c\\", Style::Text)
        ]
    );
    // Review H1f: a lone colour character is shown itself (FAR's `GetHelpColor` false), and counted.
    let found = spans("C:\\Windows", Some('\\'), &mut None);
    let text: String = found.iter().map(|span| span.text.as_str()).collect();
    assert_eq!(text, "C:\\Windows");
    assert_eq!(shown_len("C:\\Windows", Some('\\')), 10);
}

/// Review H1f: a plugin's folder with `@` in it still links to its contents from Shift+F2's page.
#[test]
fn the_plugins_page_links_a_folder_with_an_at_sign() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("my@plugin");
    std::fs::create_dir_all(&folder).unwrap();
    let text = ".Language=English,English\n.PluginContents=At plugin\n\n@Contents\n$ #At#\n";
    std::fs::write(folder.join("AtEng.hlf"), text).unwrap();
    let file =
        super::plugins::plugins_contents(std::slice::from_ref(&folder), "English", "Plugins")
            .unwrap();
    let shown = file.page(super::plugins::PLUGIN_CONTENTS, 60).unwrap();
    let found = links(&shown.rows());
    let expected = format!(
        "<{}{}>Contents",
        folder.display(),
        std::path::MAIN_SEPARATOR
    );
    assert_eq!(found[0].topic, expected);
}

#[test]
fn links_have_their_columns_and_a_centred_line_its_place() {
    let shown = page("@T\n$^#Head#\n ~One~@A@ and ~Two~@B@\n", "T", 20);
    let rows = shown.rows();
    assert_eq!(rows[0].x, 8, "\"Head\" centred in 20");
    let found = links(&rows);
    assert_eq!(
        found,
        [
            Link {
                row: 1,
                start: 1,
                end: 4,
                topic: "A".to_string()
            },
            Link {
                row: 1,
                start: 9,
                end: 12,
                topic: "B".to_string()
            },
        ]
    );
}

#[test]
fn the_search_lists_the_topics_a_line_of_which_matches() {
    let file = file(
        "@Contents\n$ #Contents#\n find here too\n@A\n$ #Alpha#\n find me\n find again\n\
         @B\n$ #Beta#\n nothing\n@C\n$ #Gamma #find##\n x\n",
    );
    let found = file.search("find", &|line: &str| line.contains("find"), 40);
    assert_eq!(found.fixed, 1);
    assert_eq!(
        found.lines,
        ["^ #find#", "   ~Alpha~@A@", "   ~Gamma find~@C@"],
        "once a topic, the contents never; the title's own line counts"
    );
}

/// The shipped files (`assets/help`) have the topics the window opens, each line laid out within the
/// window's width.
#[test]
fn the_shipped_files_have_their_topics_and_fit_the_width() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/help");
    for name in ["NovaEng.hlf", "NovaRus.hlf"] {
        let file = HelpFile::read(&dir.join(name)).expect(name);
        for topic in [CONTENTS, HELP_ON_HELP, "Index"] {
            assert!(file.has_topic(topic), "{name}: {topic}");
        }
        let shown = file.page(HELP_ON_HELP, 90).expect("the help on help");
        let widest = (shown.lines.iter())
            .map(|line| shown_len(line, Some('\\')))
            .max();
        assert!(widest < Some(90), "{name}: {:#?}", shown.lines);
        assert!(shown.lines.len() < 30, "{name}: {:#?}", shown.lines);
    }
}

#[test]
fn a_folders_files_by_language_english_when_none_matches() {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let write =
        |name: &str, text: &str| std::fs::write(dir.path().join(name), text).expect("write");
    write("NovaEng.hlf", ".Language=English,English\n@Contents\n e\n");
    write(
        "NovaRus.hlf",
        ".Language=Russian,Russian (Русский)\n@Contents\n r\n",
    );
    write(
        "AlignEng.hlf",
        ".Language=English,English\n.PluginContents=Align\n@Contents\n",
    );
    write("Notes.txt", ".Language=German,German\n");
    let found = languages(dir.path());
    let names: Vec<&str> = found.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(
        names,
        ["English", "Russian"],
        "a plugin's file is no language"
    );
    let russian = open(dir.path(), "russian").expect("a file");
    assert_eq!(russian.language, "Russian");
    let other = open(dir.path(), "German").expect("English");
    assert_eq!(other.language, "English");
    assert_eq!(open(&dir.path().join("none"), "English"), None);
}
