//! FAR's fuzzy folding (its `normalize`) on Linux, as the program folds on Windows: each character as
//! Windows folds it (`fuzzy_table`, made from `FoldStringW` and `GetStringTypeW`), a Hangul syllable
//! into its jamo (Windows' folding of those is their canonical decomposition).

use std::collections::HashMap;
use std::sync::OnceLock;

use super::fuzzy_table::{SOURCES, TARGETS};

/// The Hangul syllables and the jamo they are made of (Unicode's arithmetic decomposition).
const SYLLABLES: u32 = 0xAC00;
const SYLLABLE_COUNT: u32 = 11_172;
const LEADING: u32 = 0x1100;
const VOWEL: u32 = 0x1161;
const TRAILING: u32 = 0x11A7;
const VOWELS_TIMES_TRAILINGS: u32 = 21 * 28;
const TRAILINGS: u32 = 28;

fn table() -> &'static HashMap<char, &'static str> {
    static TABLE: OnceLock<HashMap<char, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| SOURCES.chars().zip(TARGETS.split('\0')).collect())
}

/// FAR's `normalize` of its fuzzy search: "Ĝŕžèģōŗż" is "Grzegorz", "ß" "ss", "①" "1", a mark alone
/// nothing.
pub fn fuzzy_fold(text: &str) -> String {
    let table = table();
    let mut folded = String::with_capacity(text.len());
    for ch in text.chars() {
        if let Some(jamo) = jamo(ch) {
            folded.extend(jamo.into_iter().flatten());
        } else if let Some(&own) = table.get(&ch) {
            folded.push_str(own);
        } else {
            folded.push(ch);
        }
    }
    folded
}

/// A Hangul syllable's leading consonant, vowel and trailing consonant (when it has one).
fn jamo(ch: char) -> Option<[Option<char>; 3]> {
    let index = u32::from(ch).checked_sub(SYLLABLES)?;
    if index >= SYLLABLE_COUNT {
        return None;
    }
    let trailing = index % TRAILINGS;
    Some([
        char::from_u32(LEADING + index / VOWELS_TIMES_TRAILINGS),
        char::from_u32(VOWEL + (index % VOWELS_TIMES_TRAILINGS) / TRAILINGS),
        (trailing != 0)
            .then(|| char::from_u32(TRAILING + trailing))
            .flatten(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_folding_is_fars_as_on_windows() {
        assert_eq!(fuzzy_fold("Ĝŕžèģōŗż"), "Grzegorz");
        assert_eq!(fuzzy_fold("їёй"), "іеи");
        assert_eq!(fuzzy_fold("ßß"), "ssss");
        assert_eq!(fuzzy_fold("⓪①②"), "012");
        assert_eq!(fuzzy_fold("e\u{301}"), "e", "a mark alone goes");
        assert_eq!(
            fuzzy_fold("한글"),
            "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}"
        );
        assert_eq!(fuzzy_fold(""), "");
    }
}
