//! The search's matching.

use super::*;

fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

fn sample(text: &str) -> Sample {
    Sample {
        text: text.to_string(),
        ..Sample::default()
    }
}

#[test]
fn a_sample_is_found_with_its_masks_and_case() {
    let line = chars("Ivanov Ivan");
    assert_eq!(sample("van").find(&line, 0), Some((1, 3)));
    assert_eq!(sample("VAN").find(&line, 0), Some((1, 3)), "case ignored");
    let cased = Sample {
        case: true,
        ..sample("VAN")
    };
    assert_eq!(cased.find(&line, 0), None);
    assert_eq!(sample("van").find(&line, 2), Some((8, 3)), "from a place");
    assert_eq!(sample("I?a").find(&line, 0), Some((0, 3)));
    assert_eq!(
        sample("v%I").find(&line, 0),
        Some((1, 7)),
        "the first place, the shortest run"
    );
    assert_eq!(sample("%an").find(&line, 0), Some((0, 4)));
    assert_eq!(sample("ov%").find(&line, 0), Some((4, 2)));
    assert_eq!(
        sample("v*I").find(&line, 0),
        None,
        "* is no mask by default"
    );
    assert_eq!(sample("x").find(&line, 0), None);
    assert_eq!(sample("").find(&line, 0), None);
    assert_eq!(sample("иван").find(&chars("Петров ИВАН"), 0), Some((7, 4)));
}

#[test]
fn whole_words_and_the_inversion() {
    let line = chars("Ivanov Ivan");
    let words = Sample {
        words: true,
        ..sample("ivan")
    };
    assert_eq!(words.find(&line, 0), Some((7, 4)));
    assert!(sample("ivan").matches(&line));
    let inverted = Sample {
        invert: true,
        ..sample("petr")
    };
    assert!(inverted.matches(&line));
    assert!(!inverted.matches(&chars("Petrov")));
    let masks = Sample {
        masks: ['_', '%'],
        ..sample("I_a%v")
    };
    assert_eq!(masks.find(&line, 0), Some((0, 6)));
}

#[test]
fn like_matches_the_whole_line() {
    let masks = ['?', '*'];
    assert!(like(&chars("Iv*"), &chars("Ivanov"), masks));
    assert!(like(&chars("*ov"), &chars("Ivanov"), masks));
    assert!(like(&chars("I?anov"), &chars("Ivanov"), masks));
    assert!(!like(&chars("Iv"), &chars("Ivanov"), masks));
    assert!(like(&chars(""), &chars(""), masks));
    assert!(!like(&chars(""), &chars("x"), masks));
    assert!(like(&chars("**"), &chars(""), masks));
}

#[test]
fn a_match_is_replaced_keeping_the_masked_characters() {
    let s = sample("van");
    let line = chars("Ivanov");
    assert_eq!(s.replace(&line, (1, 3), "gor"), (chars("Igorov"), 4));
    assert_eq!(s.replace(&line, (1, 3), ""), (chars("Iov"), 1));
    assert_eq!(s.replace(&line, (1, 3), "?X?"), (chars("IvXnov"), 4));
    assert_eq!(
        s.replace(&line, (1, 3), "%!"),
        (chars("Iva!ov"), 4),
        "% keeps two"
    );
    assert_eq!(s.replace(&line, (1, 3), "longer"), (chars("Ilongerov"), 7));
}

fn field(kind: u8, len: usize, decimals: u8) -> Field {
    Field {
        name: b"F".to_vec(),
        kind,
        offset: 1,
        len,
        decimals,
        flags: 0,
        null: None,
        varying: None,
        descriptor: [0; 32],
    }
}

fn holds(field: &Field, value: &[u8], relation: usize, text: &str) -> bool {
    let mut record = vec![b' '];
    record.extend_from_slice(value);
    let condition = Condition {
        field: 0,
        relation,
        text: text.to_string(),
    };
    let formats = Formats::default();
    let decode = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    condition.holds(field, &record, &formats, decode, ['?', '*'])
}

#[test]
fn conditions_compare_by_the_fields_kind() {
    let number = field(b'N', 8, 2);
    assert!(holds(&number, b"   22.00", 2, "5"), "22 > 5 as numbers");
    assert!(!holds(&number, b"   22.00", 4, "5"));
    assert!(holds(&number, b"   22.00", 0, "22"));
    assert!(holds(&number, b"   22.00", 3, "22.00"));
    let text = field(b'C', 10, 0);
    assert!(holds(&text, b"Ivanov    ", 0, "Iv*"));
    assert!(holds(&text, b"Ivanov    ", 1, "Petrov"));
    assert!(
        holds(&text, b"Ivanov    ", 4, "J"),
        "over the sample's length"
    );
    assert!(holds(&text, b"Ivanov    ", 3, "Iv"));
    assert!(!holds(&text, b"Ivanov    ", 2, "Iv"));
    let date = field(b'D', 8, 0);
    assert!(holds(&date, b"20261203", 2, "01/12/2026"));
    assert!(holds(&date, b"20261203", 0, "03/12/2026"));
    let integer = field(b'I', 4, 0);
    assert!(holds(&integer, &(-7i32).to_le_bytes(), 4, "0"));
    let memo = field(b'M', 10, 0);
    assert!(!holds(&memo, b"         1", 1, "x"), "a memo never holds");
}
