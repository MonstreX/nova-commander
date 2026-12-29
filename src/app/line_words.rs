//! The words of an edit line as FAR's `Edit` tells them: where Ctrl+Left and Ctrl+Right go, the word
//! under a double click, pasted text on one line.

use std::ops::Range;

/// FAR's default word dividers (ADR-0028).
use crate::vfs::text::WORD_DIVIDERS;

/// Where Ctrl+Left goes from `cursor`; `after_divider` also stops after a word divider (Ctrl+Shift+Left).
pub(super) fn word_start(chars: &[char], cursor: usize, after_divider: bool) -> usize {
    let mut at = cursor.min(chars.len()).saturating_sub(1);
    while at > 0 {
        let (here, before) = (chars[at], chars[at - 1]);
        let word_start = !is_word_divider(here) && is_word_divider(before) && !is_blank(here);
        let gap_before = is_blank(before) || (after_divider && is_word_divider(before));
        if word_start || (!is_blank(here) && gap_before) {
            break;
        }
        at -= 1;
    }
    at
}

/// Where Ctrl+Right goes from `cursor`; `after_divider` also stops after a word divider.
pub(super) fn word_end(chars: &[char], cursor: usize, after_divider: bool) -> usize {
    if cursor >= chars.len() {
        return cursor;
    }
    let mut at = cursor + 1;
    while at < chars.len() {
        let (here, before) = (chars[at], chars[at - 1]);
        let word_end = is_word_divider(here) && !is_word_divider(before);
        let gap_before = is_blank(before) || (after_divider && is_word_divider(before));
        if word_end || (!is_blank(here) && gap_before) {
            break;
        }
        at += 1;
    }
    at
}

/// FAR's `flatten_string`: line breaks at the start and the end go, each run inside becomes a space.
pub(super) fn flatten(text: &str) -> String {
    let parts: Vec<&str> = text
        .split(['\r', '\n'])
        .filter(|part| !part.is_empty())
        .collect();
    parts.join(" ")
}

/// FAR's `FindWordInString`: the run of word characters around `at`; between two dividers the one
/// character there (not a blank).
pub(super) fn word_around(chars: &[char], at: usize) -> Option<Range<usize>> {
    if chars.is_empty() || at > chars.len() {
        return None;
    }
    let divides = |ch: &char| is_word_divider(*ch) || ch.is_whitespace();
    let mut begin = chars[..at].iter().rposition(divides).map_or(0, |i| i + 1);
    let mut end = chars[at..]
        .iter()
        .position(divides)
        .map_or(chars.len(), |i| at + i);
    if begin == end {
        if begin == chars.len() {
            if !chars[begin - 1].is_whitespace() {
                begin -= 1;
            }
        } else if !chars[begin].is_whitespace() {
            end += 1;
        } else if begin > 0 && !chars[begin - 1].is_whitespace() {
            begin -= 1;
        }
    }
    (begin != end).then_some(begin..end)
}

pub(super) fn is_word_divider(ch: char) -> bool {
    WORD_DIVIDERS.contains(ch)
}

pub(super) fn is_blank(ch: char) -> bool {
    ch == ' ' || ch == '\t'
}
