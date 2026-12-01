use super::*;

/// The topics the code shows (its dialog's, the command line's usage, the one shown when none is
/// found) are in both help files, and the help files are help files by the plugin's own reading.
#[test]
fn its_help_files_have_the_topics_it_shows() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("help");
    for file in ["HlfviewerEng.hlf", "HlfviewerRus.hlf"] {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let mut read = |at: usize| lines.get(at).map(|line| line.to_string());
        assert!(topic::looks_like_help(&mut read, lines.len()), "{file}");
        for topic in ["Config", "cmd", CONTENTS, "editor"] {
            assert!(
                lines
                    .iter()
                    .any(|line| topic::topic_of(line) == Some(topic)),
                "{file}: {topic}"
            );
        }
    }
}

#[test]
fn a_files_link_names_the_file_and_the_topic() {
    let file = Path::new("dir").join("x.hlf");
    assert_eq!(
        file_link(&file, Some("Config")),
        format!("<{}>Config", file.display())
    );
    assert_eq!(
        file_link(&file, None),
        format!("<{}>Contents", file.display())
    );
}

#[test]
fn a_temporary_help_file_is_new_each_time() {
    let temp = tempfile::tempdir().unwrap();
    let one = temporary(temp.path(), "a").unwrap();
    let two = temporary(temp.path(), "b").unwrap();
    assert_ne!(one, two);
    assert_eq!(std::fs::read_to_string(&one).unwrap(), "a");
    assert_eq!(one.extension().unwrap(), "hlf");
    assert!(
        temporary(&temp.path().join("none"), "c").is_none(),
        "no such folder"
    );
}
