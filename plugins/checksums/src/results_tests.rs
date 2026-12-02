use super::*;
use crate::algorithm::Algorithm;

#[test]
fn the_list_fits_its_lines_and_the_screen() {
    let lines = vec!["x".repeat(70); 40];
    assert_eq!(
        list_size(&lines, (120, 50)),
        (74, 40),
        "the frame and margins"
    );
    assert_eq!(list_size(&lines, (80, 25)), (68, 17), "within the screen");
    assert_eq!(
        list_size(&["a".to_string()], (120, 50)),
        (54, 15),
        "at least"
    );
}

#[test]
fn entries_are_shown_as_their_lines_and_copied_whole() {
    let entry = Entry {
        name: "a.txt".to_string(),
        sum: "352441c2".to_string(),
        algorithm: Algorithm::Crc32,
    };
    assert_eq!(shown(&entry), "a.txt 352441c2");
    let end = if cfg!(windows) { "\r\n" } else { "\n" };
    let lines = ["one".to_string(), "two".to_string()];
    assert_eq!(clipboard_text(&lines), format!("one{end}two"));
}
