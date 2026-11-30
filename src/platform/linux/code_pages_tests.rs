use super::*;

#[test]
fn the_locale_names_windows_code_pages_as_far2l_takes_them() {
    for (locale, pages) in [
        ("ru_RU.UTF-8", (866, 1251)),
        ("uk_UA", (866, 1251)),
        ("en_US.UTF-8", (437, 1252)),
        ("en_GB.UTF-8", (850, 1252)),
        ("de_DE@euro", (850, 1252)),
        ("pl_PL.ISO-8859-2", (852, 1250)),
        ("el_GR.UTF-8", (737, 1253)),
        ("ja_JP.eucJP", (932, 932)),
        ("zh_CN.GB18030", (936, 936)),
        ("zh_TW.UTF-8", (950, 950)),
        ("ru", (866, 1251)),
    ] {
        assert_eq!(pages_of_locale(locale), pages, "{locale}");
    }
    for unknown in ["C.UTF-8", "C", "POSIX", "", "xx_YY.UTF-8"] {
        assert_eq!(
            pages_of_locale(unknown),
            (866, 1251),
            "{unknown:?}: far2l's"
        );
    }
}

#[test]
fn the_locale_is_the_first_of_lc_all_lc_ctype_and_lang() {
    let of = |vars: &[(&str, &str)]| {
        user_locale(|name| {
            (vars.iter())
                .find(|(known, _)| *known == name)
                .map(|(_, value)| (*value).to_string())
        })
    };
    let all = [
        ("LC_ALL", "de_DE"),
        ("LC_CTYPE", "ru_RU"),
        ("LANG", "en_US"),
    ];
    assert_eq!(of(&all), "de_DE");
    assert_eq!(of(&all[1..]), "ru_RU");
    assert_eq!(
        of(&[("LC_ALL", ""), ("LANG", "en_US")]),
        "en_US",
        "empty is unset"
    );
    assert_eq!(of(&[]), "");
}

#[test]
fn every_page_of_every_locale_is_read() {
    let pages = installed_code_pages();
    assert!(
        pages.windows(2).all(|pair| pair[0].id < pair[1].id),
        "sorted, once each"
    );
    for (oem, ansi, names) in LOCALE_PAGES {
        for page in [oem, ansi] {
            assert!(
                pages.iter().any(|known| known.id == page),
                "{page} of {names:?}"
            );
        }
    }
    let (oem, ansi) = UNKNOWN_LOCALE;
    assert!(
        pages.iter().any(|known| known.id == oem) && pages.iter().any(|known| known.id == ansi)
    );
    for page in SINGLE_BYTE_PAGES {
        assert_eq!(page.high.chars().count(), 128, "{}", page.id);
    }
}

#[test]
fn a_single_byte_page_reads_and_writes_by_its_table() {
    assert_eq!(
        decode_page(1251, b"a\xEF\xF0\xE8", false),
        ("aпри".to_string(), 4)
    );
    assert_eq!(encode_page(1251, "aпри"), b"a\xEF\xF0\xE8");
    assert_eq!(encode_page(866, "при"), b"\xAF\xE0\xA8");
    assert_eq!(encode_page(20866, "при"), b"\xD0\xD2\xC9");
    assert_eq!(decode_page(437, b"\xB0\xDB", true).0, "░█");
    assert_eq!(
        encode_page(1251, "ä€"),
        b"?\x88",
        "what it has not is its ?"
    );
}

#[test]
fn a_single_byte_page_goes_there_and_back_byte_for_byte() {
    let every: Vec<u8> = (0..=u8::MAX).collect();
    for page in SINGLE_BYTE_PAGES {
        let (text, used) = decode_page(page.id, &every, false);
        assert_eq!(used, 256);
        assert_eq!(encode_page(page.id, &text), every, "{}", page.id);
    }
}

#[test]
fn a_double_byte_character_cut_waits_for_its_second_byte() {
    // Shift-JIS "あ" is 82 A0.
    let (text, used) = decode_page(932, b"a\x82\xA0b\x82", false);
    assert_eq!((text.as_str(), used), ("aあb", 4));
    let (text, used) = decode_page(932, b"a\x82", true);
    assert_eq!(used, 2, "the last bytes are all taken");
    assert!(text.starts_with('a'));
    assert_eq!(encode_page(932, "aあ"), b"a\x82\xA0");
    assert_eq!(
        encode_page(949, "\u{1F600}"),
        b"?",
        "what it has not is its ?"
    );
}

#[test]
fn a_long_character_cut_waits_for_the_rest() {
    let bytes = "яя".as_bytes();
    assert_eq!(decode_page(65001, &bytes[..3], false), ("я".to_string(), 2));
    // GB18030's U+0080 is 81 30 81 30.
    let four = b"a\x81\x30\x81\x30";
    for cut in 2..5 {
        assert_eq!(
            decode_page(54936, &four[..cut], false),
            ("a".to_string(), 1),
            "{cut}"
        );
    }
    assert_eq!(decode_page(54936, four, false), ("a\u{80}".to_string(), 5));
    assert_eq!(encode_page(54936, "a\u{80}"), four);
}

#[test]
fn a_page_with_no_table_is_utf8() {
    assert_eq!(decode_page(12345, "при".as_bytes(), true).0, "при");
    assert_eq!(encode_page(12345, "при"), "при".as_bytes());
}
