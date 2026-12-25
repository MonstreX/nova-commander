use super::*;

/// FAR's own table (`processname.cpp`, `TEST_CASE("ConvertWildcards")`): each mask with the names it
/// was tried on and what they became. An empty mask and one without `*` or `?` are FAR's whole-name
/// cases, not masks: the engine never calls the rules for them.
const FAR_TABLE: &[(&str, &[(&str, &str)])] = &[
    (
        "A?Z*",
        &[
            ("", "AZ"),
            ("1", "AZ"),
            ("12", "A2Z"),
            ("1.txt", "AZ.txt"),
            ("12.txt", "A2Z.txt"),
            ("123", "A2Z"),
            ("123.txt", "A2Z.txt"),
            ("1234", "A2Z4"),
            ("1234.txt", "A2Z4.txt"),
        ],
    ),
    (
        "*.txt",
        &[
            ("", ".txt"),
            ("a", "a.txt"),
            ("b.dat", "b.txt"),
            ("c.x.y", "c.x.txt"),
        ],
    ),
    (
        "*?.bak",
        &[
            ("", ".bak"),
            ("a", "a.bak"),
            ("b.dat", "b.dat.bak"),
            ("c.x.y", "c.x.y.bak"),
        ],
    ),
    (
        "?????.?????",
        &[
            ("", ""),
            ("a", "a"),
            ("a.b", "a.b"),
            ("a.b.c", "a.b"),
            ("part1.part2.part3", "part1.part2"),
            ("123456.123456.123456", "12345.12345"),
        ],
    ),
    (
        "*_NEW.*",
        &[
            ("", "_NEW"),
            ("abcd_12345.txt", "abcd_NEW.txt"),
            ("abc_newt_1.dat", "abc_newt_NEW.dat"),
            ("abcd_123.a_b", "abcd_123.a_NEW"),
        ],
    ),
    (
        "?x.????999.*rForTheCourse",
        &[
            ("", "x.999.rForTheCourse"),
            ("part1.part2", "px.part999.rForTheCourse"),
            ("part1.part2.part3", "px.part999.parForTheCourse"),
            ("a.b.c", "ax.b999.crForTheCourse"),
            ("a.b.CarPart3BEER", "ax.b999.CarParForTheCourse"),
        ],
    ),
    (
        "*.*.2",
        &[
            ("", "..2"),
            ("1", "1..2"),
            ("1.2", "1.2.2"),
            ("1.1.1", "1.1.1.2"),
        ],
    ),
    ("test.*", &[("", "test"), ("1", "test"), ("1.2", "test.2")]),
    ("t*?.", &[("", "t"), ("1", "t"), ("1.2", "t.2")]),
    ("t?*.", &[("", "t"), ("1", "t"), ("1.2", "t")]),
    ("t*?.*", &[("", "t"), ("1", "t"), ("1.2", "t.2")]),
    (
        "*.*.*.txt",
        &[("", "...txt"), ("1", "1...txt"), ("1.2", "1.2..txt")],
    ),
    (
        "[a-cf]*.txt",
        &[
            ("", "[a-cf].txt"),
            ("1", "[a-cf].txt"),
            ("1.2", "[a-cf].txt"),
        ],
    ),
    (
        "*[a-cf].t[]x[]t",
        &[
            ("", "[a-cf].t[]x[]t"),
            ("1", "1[a-cf].t[]x[]t"),
            ("1.2", "1.2[a-cf].t[]x[]t"),
        ],
    ),
    (
        "*a*a*a*a*a*a*a*a*b",
        &[
            ("", "aaaaaaaab"),
            ("1", "1aaaaaaaab"),
            ("1.2", "1.2aaaaaaaab"),
        ],
    ),
    ("[t-]*", &[("", "[t-]"), ("1", "[t-]"), ("1.2", "[t-].2")]),
    (
        "*?**??*???*.??*?",
        &[("", "*"), ("1", "1*"), ("1.2", "1.2*")],
    ),
];

#[test]
fn far_s_own_table_of_masks() {
    for (mask, cases) in FAR_TABLE {
        for (source, expected) in *cases {
            assert_eq!(far_rules(source, mask), *expected, "{source:?} by {mask:?}");
        }
    }
}

/// The owner's friend's renames (2026-12-25): F6 with `*.clear` on `R:\Crossway` and `*.old` on
/// `G:\Курсы` - refused with "os error 123" when the mask went to Windows as a name.
#[test]
fn the_friends_masks_add_an_extension_by_both_rules() {
    for rules in [far_rules, older_rules] {
        assert_eq!(rules("Crossway", "*.clear"), "Crossway.clear");
        assert_eq!(rules("Курсы", "*.old"), "Курсы.old");
        assert_eq!(rules("report.txt", "*.bak"), "report.bak");
        assert_eq!(rules("archive.tar.gz", "*"), "archive.tar.gz");
        assert_eq!(rules("a.txt", "*.*"), "a.txt");
        // Each plain character of the mask stands for one of the name's (Windows' `ren`): `*` adds
        // what is left.
        assert_eq!(rules("a.txt", "new_*"), "new_.txt");
    }
}

/// far2l's older rules where they part from FAR's: `?` takes a dot, `*.ext` ends at the last dot, `.`
/// skips the name's dot only with a `*` or `?` after it.
#[test]
fn far2l_s_rules_where_they_part_from_far_s() {
    // `?` takes the dot (FAR's stops at it).
    assert_eq!(older_rules("a.b.c", "?????"), "a.b.c");
    assert_eq!(far_rules("a.b.c", "?????"), "a");
    // `*.ext`: up to the name's last dot by both, as long as the mask has no dot after it.
    assert_eq!(older_rules("c.x.y", "*.txt"), "c.x.txt");
    // `*.*.2`: far2l's `*` stops at the first dot (the mask has a dot after), FAR's at the last.
    assert_eq!(older_rules("1.1.1", "*.*.2"), "1.1.2");
    assert_eq!(far_rules("1.1.1", "*.*.2"), "1.1.1.2");
    // A plain `.` keeps the name where it was when nothing wild follows.
    assert_eq!(older_rules("ab.cd", "*.x"), "ab.x");
    assert_eq!(older_rules("ab", "?.c"), "a.c");
    // `?` past the name's end adds nothing; a final dot goes.
    assert_eq!(older_rules("a", "???"), "a");
    // `*.`: up to the last dot, the dot dropped at the end.
    assert_eq!(older_rules("a.b", "*."), "a");
    assert_eq!(older_rules("", "*.txt"), ".txt");
}

#[test]
fn a_mask_is_a_name_with_a_star_or_a_question_mark() {
    assert!(is_mask("*.clear"));
    assert!(is_mask("a?c"));
    assert!(!is_mask("Crossway.clear"));
    assert!(!is_mask("[a-c].txt"));
}
