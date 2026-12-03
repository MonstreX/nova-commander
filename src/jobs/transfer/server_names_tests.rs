//! A server's names coming down and going up as WinSCP's: the case, the characters Windows refuses as
//! tokens and back, a name that would leave its folder on the disk never kept.

use super::*;

fn settings(name_case: NameCase, replace_invalid: bool) -> TransferSettings {
    TransferSettings {
        name_case,
        replace_invalid,
        ..TransferSettings::default()
    }
}

#[test]
fn the_case_changes_as_winscps() {
    let cases = [
        (NameCase::Keep, "Read Me.TXT"),
        (NameCase::Upper, "READ ME.TXT"),
        (NameCase::Lower, "read me.txt"),
        (NameCase::FirstUpper, "Read me.txt"),
        (NameCase::LowerShort, "Read Me.TXT"),
    ];
    for (case, expected) in cases {
        let changed = target_name("Read Me.TXT", &settings(case, false), true);
        assert_eq!(changed, expected, "{case:?}");
    }
    let short = settings(NameCase::LowerShort, false);
    assert_eq!(target_name("README.TXT", &short, false), "readme.txt");
    assert_eq!(target_name("LONGNAME1.TXT", &short, false), "LONGNAME1.TXT");
    assert_eq!(
        target_name("", &settings(NameCase::FirstUpper, false), false),
        ""
    );
}

#[test]
fn a_servers_name_comes_down_as_a_windows_one() {
    for (name, expected) in [
        ("plain.txt", "plain.txt"),
        ("a:b*c?.txt", "a%3Ab%2Ac%3F.txt"),
        ("back\\slash", "back%5Cslash"),
        ("<\"|>", "%3C%22%7C%3E"),
        ("100%", "100%"),
        ("50%off", "50%off"),
        ("a%3Ab", "a%253Ab"),
        ("name.", "name%2E"),
        ("name ", "name%20"),
        ("con", "con%00"),
        ("NUL.txt", "NUL%00.txt"),
        ("console", "console"),
        ("x\0y", "x%00y"),
    ] {
        assert_eq!(valid_local_file_name(name), expected, "{name:?}");
    }
}

#[test]
fn a_windows_name_goes_up_as_the_servers() {
    for name in [
        "a:b*c?.txt",
        "back\\slash",
        "<\"|>",
        "100%",
        "a%3Ab",
        "name.",
        "name ",
        "con",
        "NUL.txt",
        "plain.txt",
    ] {
        assert_eq!(restore_chars(&valid_local_file_name(name)), name, "{name}");
    }
    assert_eq!(restore_chars("a%2Fb"), "a%2Fb", "no server's name holds /");
    assert_eq!(restore_chars("x%20y"), "x%20y", "a space only at the end");
    assert_eq!(restore_chars("%2E"), "%2E", "a lone dot stays");
    assert_eq!(restore_chars("file%00"), "file%00", "not a reserved name");
    assert_eq!(restore_chars("50%"), "50%");
    let up = settings(NameCase::Keep, true);
    assert_eq!(target_name("a%3Ab.txt", &up, false), "a:b.txt");
    let kept = settings(NameCase::Keep, false);
    assert_eq!(target_name("a%3Ab.txt", &kept, false), "a%3Ab.txt");
}

#[test]
fn a_servers_name_stays_in_its_folder_on_the_disk() {
    let kept = settings(NameCase::Keep, false);
    for name in [
        "..",
        ".",
        "..\\..\\evil.exe",
        "C:evil",
        "a/b",
        " .. ",
        "x\0",
    ] {
        let changed = target_name(name, &kept, true);
        assert!(!walks_out(&changed), "{name:?} -> {changed}");
        assert_eq!(
            std::path::Path::new(&changed).components().count(),
            1,
            "{changed}"
        );
    }
    assert_eq!(target_name("a*b", &kept, true), "a*b", "the setting kept");
    assert_eq!(target_name("a.", &kept, true), "a.");
}

/// `ncLowerCaseShort`'s 8.3 at its edges: twelve characters and a base of eight are short, one more of
/// either is not; a name without an extension is short too.
#[test]
fn a_short_name_is_one_of_eight_and_three_at_most() {
    let short = settings(NameCase::LowerShort, false);
    for (name, expected) in [
        ("ABCDEFGH.TXT", "abcdefgh.txt"),
        ("README", "readme"),
        ("ABCD.TXTTXTTX", "ABCD.TXTTXTTX"),
        ("ABCDEFGHI.T", "ABCDEFGHI.T"),
        ("ABCDEFGHIJKLM", "ABCDEFGHIJKLM"),
    ] {
        assert_eq!(target_name(name, &short, true), expected, "{name}");
    }
}

/// With "Replace invalid characters" a download's name is written as Windows takes it, after its case
/// changed; an upload's read back.
#[test]
fn the_setting_replaces_a_downloads_characters() {
    let down = settings(NameCase::Keep, true);
    assert_eq!(target_name("a:b?", &down, true), "a%3Ab%3F");
    assert_eq!(target_name("a%3Ab", &down, true), "a%253Ab");
    let upper = settings(NameCase::Upper, true);
    assert_eq!(target_name("nul.txt", &upper, true), "NUL%00.TXT");
    assert_eq!(target_name("a%3ab", &upper, false), "A:B");
}

/// Only `%` before a token's character is itself a token: `%41` names `A` nowhere, so it stays as it
/// is both ways; `%00` is a token only of a reserved name, before its extension or at its end.
#[test]
fn only_the_tokens_characters_are_tokens() {
    assert_eq!(valid_local_file_name("%41"), "%41");
    assert_eq!(valid_local_file_name("%00"), "%00");
    assert_eq!(restore_chars("%41"), "%41");
    assert_eq!(restore_chars("a%41"), "a%41");
    assert_eq!(
        restore_chars("co%00n"),
        "co%00n",
        "not before the extension"
    );
    assert_eq!(restore_chars("lpt1%00"), "lpt1");
    assert_eq!(restore_chars("%00"), "%00", "no name without it");
    assert_eq!(restore_chars("a%2Eb"), "a%2Eb", "a dot only at the end");
    assert_eq!(restore_chars("a%2E"), "a.");
    assert_eq!(restore_chars("a%25"), "a%");
    assert_eq!(restore_chars("a%3"), "a%3", "a token cut short");
}

#[test]
fn only_names_that_leave_their_folder_walk_out() {
    for name in [
        "", ".", "..", "...", " ", " . ", ". .", "a\\b", "a/b", "C:x", "x\0", "\\",
    ] {
        assert!(walks_out(name), "{name:?}");
    }
    for name in [
        "a", ".a", "a.", "..a", "a..", " a ", "a b", "a*b", "a?b", "a%3Ab",
    ] {
        assert!(!walks_out(name), "{name:?}");
    }
}
