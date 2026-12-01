use super::*;

fn reader(text: &'static str) -> (impl FnMut(usize) -> Option<String>, usize) {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let count = lines.len();
    (move |at: usize| lines.get(at).cloned(), count)
}

#[test]
fn a_topic_line_is_an_at_sign_and_a_name_without_an_equals_sign() {
    assert_eq!(topic_of("@Contents"), Some("Contents"));
    assert_eq!(
        topic_of("@Config  "),
        Some("Config"),
        "trailing blanks dropped"
    );
    assert_eq!(topic_of("@-"), None, "a block's mark");
    assert_eq!(topic_of("@+"), None);
    assert_eq!(topic_of("@Alias=Contents"), None, "an alias");
    assert_eq!(topic_of("@"), None);
    assert_eq!(topic_of(" @Indented"), None);
    assert_eq!(topic_of("text"), None);
}

#[test]
fn the_topic_is_looked_for_up_from_the_line_then_down() {
    let (mut read, lines) = reader(".Language=English,English\n\n@One\n text\n@-\n@Two\n more\n");
    assert_eq!(
        find_topic(&mut read, 3, lines, false).as_deref(),
        Some("One")
    );
    assert_eq!(
        find_topic(&mut read, 6, lines, false).as_deref(),
        Some("Two")
    );
    assert_eq!(
        find_topic(&mut read, 5, lines, false).as_deref(),
        Some("Two"),
        "on its line"
    );
    assert_eq!(find_topic(&mut read, 1, lines, false), None, "none above");
    assert_eq!(
        find_topic(&mut read, 1, lines, true).as_deref(),
        Some("One")
    );
    assert_eq!(
        find_topic(&mut read, 99, lines, false).as_deref(),
        Some("Two"),
        "past the end"
    );
    assert_eq!(find_topic(&mut read, 6, lines, true), None, "none below");
}

#[test]
fn a_help_file_has_its_language_in_its_first_three_lines_and_a_topic() {
    let (mut read, lines) = reader("\n.language=English,English\n\n@Contents\n");
    assert!(
        looks_like_help(&mut read, lines),
        "any case, on the second line"
    );
    let (mut read, lines) = reader("\n\n\n.Language=English,English\n@Contents\n");
    assert!(
        !looks_like_help(&mut read, lines),
        "the fourth line is too late"
    );
    let (mut read, lines) = reader(".Language=English,English\n\n@A=B\n");
    assert!(!looks_like_help(&mut read, lines), "no topic");
    let (mut read, lines) = reader(".Language=English\n@Contents\n");
    assert!(!looks_like_help(&mut read, lines), "fewer than three lines");
    let (mut read, lines) = reader("text\nmore\n@Contents\n");
    assert!(!looks_like_help(&mut read, lines), "no language");
}
