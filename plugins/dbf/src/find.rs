//! LookDBF's search, the matching part (`FindCompare`, `Like`, `CondVal`, `CondCheck`, `CondCompare`,
//! `CondYes`, `ReplaceStr`): a sample with its masks (by default `?` one character, `%` any run) found in a field's
//! text, Alt+F7's two conditions on a record, a match replaced.

use crate::dates;
use crate::numbers;
use crate::table::Field;
use crate::value::{self, Formats};

/// The relations of a condition, as LookDBF lists them.
pub const RELATIONS: [&str; 6] = ["=", "<>", ">", ">=", "<", "<="];
/// The operators joining two conditions (`N/A`: the first only).
pub const OPERATORS: [&str; 5] = ["N/A", "AND", "OR", "XOR", "NXOR"];

/// F7's sample and its options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub text: String,
    /// Case sensitive.
    pub case: bool,
    /// In all the shown fields (else the current one).
    pub all: bool,
    /// Fields not holding the sample.
    pub invert: bool,
    /// Whole words only.
    pub words: bool,
    /// The masks: one character, any run.
    pub masks: [char; 2],
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            text: String::new(),
            case: false,
            all: false,
            invert: false,
            words: false,
            masks: ['?', '%'],
        }
    }
}

fn upper(ch: char) -> char {
    ch.to_uppercase().next().unwrap_or(ch)
}

fn is_word(ch: Option<&char>) -> bool {
    ch.is_some_and(|ch| ch.is_alphanumeric())
}

impl Sample {
    fn fold(&self, ch: char) -> char {
        if self.case { ch } else { upper(ch) }
    }

    /// The sample's first match in `line` from `from` on: its place and length (none for an empty
    /// sample).
    pub fn find(&self, line: &[char], from: usize) -> Option<(usize, usize)> {
        let sample: Vec<char> = (self.text.chars())
            .map(|ch| {
                if self.masks.contains(&ch) {
                    ch
                } else {
                    self.fold(ch)
                }
            })
            .collect();
        if sample.is_empty() {
            return None;
        }
        let line: Vec<char> = line.iter().map(|&ch| self.fold(ch)).collect();
        (from..=line.len()).find_map(|start| {
            let end = match_at(&sample, &line, start, self.masks)?;
            let words = !self.words
                || (!is_word(start.checked_sub(1).and_then(|at| line.get(at)))
                    && !is_word(line.get(end)));
            words.then_some((start, end - start))
        })
    }

    /// A field's text found (or, inverted, not found).
    pub fn matches(&self, line: &[char]) -> bool {
        self.find(line, 0).is_some() != self.invert
    }

    /// `line` with the match at `place` (`len` long) replaced by `with`: `with`'s one-character mask
    /// keeps the character it stands on, its any-run mask stands for as many of those as fill the
    /// match's length (LookDBF's `ReplaceStr`). The new text and where the search goes on.
    pub fn replace(
        &self,
        line: &[char],
        (place, len): (usize, usize),
        with: &str,
    ) -> (Vec<char>, usize) {
        let [single, multi] = self.masks;
        let with: Vec<char> = with.chars().collect();
        let runs = with.iter().filter(|&&ch| ch == multi).count();
        let fixed = with.len() - runs;
        let mut extra = vec![0usize; runs];
        if runs > 0 {
            for at in 0..len.saturating_sub(fixed) {
                extra[at % runs] += 1;
            }
        }
        let mut pattern = Vec::new();
        let mut run = 0;
        for &ch in &with {
            if ch == multi {
                pattern.extend(std::iter::repeat_n(single, extra[run]));
                run += 1;
            } else {
                pattern.push(ch);
            }
        }
        let put = (pattern.iter().enumerate()).map(|(at, &ch)| {
            if ch == single {
                line.get(place + at).copied().unwrap_or(' ')
            } else {
                ch
            }
        });
        let mut text: Vec<char> = line[..place.min(line.len())].to_vec();
        text.extend(put);
        text.extend(line.iter().skip(place + len));
        (text, place + pattern.len())
    }
}

/// The earliest end of `sample` matched from `at` on in `line`, the line free to go on past it.
fn match_at(
    sample: &[char],
    line: &[char],
    at: usize,
    [single, multi]: [char; 2],
) -> Option<usize> {
    let (mut s, mut l) = (0, at);
    let mut star: Option<(usize, usize)> = None;
    loop {
        if s == sample.len() {
            return Some(l);
        }
        if sample[s] == multi {
            while s < sample.len() && sample[s] == multi {
                s += 1;
            }
            if s == sample.len() {
                return Some(l);
            }
            star = Some((s, l));
            continue;
        }
        if l < line.len() && (sample[s] == single || sample[s] == line[l]) {
            s += 1;
            l += 1;
            continue;
        }
        let (after, from) = star?;
        if from >= line.len() {
            return None;
        }
        star = Some((after, from + 1));
        (s, l) = (after, from + 1);
    }
}

/// `line` matched whole by `sample` (LookDBF's `Like`).
pub fn like(sample: &[char], line: &[char], [single, multi]: [char; 2]) -> bool {
    let (mut s, mut l) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while l < line.len() {
        if s < sample.len() && sample[s] == multi {
            s += 1;
            star = Some((s, l));
            continue;
        }
        if s < sample.len() && (sample[s] == single || sample[s] == line[l]) {
            s += 1;
            l += 1;
            continue;
        }
        let Some((after, from)) = star else {
            return false;
        };
        star = Some((after, from + 1));
        (s, l) = (after, from + 1);
    }
    sample[s..].iter().all(|&ch| ch == multi)
}

/// One of Alt+F7's conditions: a field, a relation, a value as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Condition {
    /// The field's index in the table.
    pub field: usize,
    pub relation: usize,
    pub text: String,
}

/// Alt+F7's search: one condition or two joined.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Conditions {
    pub first: Condition,
    /// An index into [`OPERATORS`] (0: the first condition only).
    pub operator: usize,
    pub second: Condition,
}

fn relate<T: PartialOrd>(value: T, sample: T, relation: usize) -> bool {
    match relation {
        0 => value == sample,
        1 => value != sample,
        2 => value > sample,
        3 => value >= sample,
        4 => value < sample,
        _ => value <= sample,
    }
}

/// A text compared over the sample's length (LookDBF's byte comparison), `=` / `<>` by its masks.
fn relate_text(value: &[char], sample: &[char], relation: usize, masks: [char; 2]) -> bool {
    match relation {
        0 => like(sample, value, masks),
        1 => !like(sample, value, masks),
        _ => {
            for (at, &want) in sample.iter().enumerate() {
                let have = value.get(at).copied().unwrap_or('\0');
                if have != want {
                    return if relation < 4 {
                        have > want
                    } else {
                        have < want
                    };
                }
            }
            matches!(relation, 3 | 5)
        }
    }
}

fn le_u32(bytes: &[u8], at: usize) -> u32 {
    let mut word = [0u8; 4];
    word.copy_from_slice(&bytes[at..at + 4]);
    u32::from_le_bytes(word)
}

fn le_i64(bytes: &[u8]) -> i64 {
    let mut word = [0u8; 8];
    word.copy_from_slice(&bytes[..8]);
    i64::from_le_bytes(word)
}

/// A date's or a stamp's digits (`yyyymmdd`, `yyyymmddhhmmss`) of `text` in its format.
fn stamp_digits(text: &str, format: &dates::DateFormat, time: bool) -> Vec<char> {
    let Some(stamp) = format.read(text) else {
        return Vec::new();
    };
    let mut digits = format!("{:04}{:02}{:02}", stamp.year, stamp.month, stamp.day);
    if time {
        digits.push_str(&format!(
            "{:02}{:02}{:02}",
            stamp.hour, stamp.minute, stamp.second
        ));
    }
    digits.chars().collect()
}

impl Condition {
    /// The condition on `record`: the field's value against the typed one by the field's kind (memos,
    /// pictures and the system field never hold); `text` the field's text decoded.
    pub fn holds(
        &self,
        field: &Field,
        record: &[u8],
        formats: &Formats,
        text: impl Fn(&[u8]) -> String,
        masks: [char; 2],
    ) -> bool {
        let bytes = value::bytes(field, record);
        let rel = self.relation;
        let decimals = u32::from(field.decimals);
        match field.kind {
            b'M' | b'G' | b'P' | b'0' => false,
            b'N' | b'F' => relate(
                numbers::field_scaled(bytes, field.decimals),
                numbers::scaled(&self.text, 0, decimals),
                rel,
            ),
            b'I' if bytes.len() >= 4 => relate(
                i64::from(le_u32(bytes, 0).cast_signed()),
                numbers::scaled(&self.text, 0, 0),
                rel,
            ),
            b'Y' if bytes.len() >= 8 => {
                relate(le_i64(bytes), numbers::scaled(&self.text, 0, 4), rel)
            }
            b'B' if bytes.len() >= 8 => {
                let sample = numbers::scaled(&self.text, 0, decimals) as f64
                    / 10f64.powi(decimals.cast_signed());
                relate(numbers::field_double(bytes), sample, rel)
            }
            b'T' if bytes.len() == 8 => {
                let sample = formats.time.read(&self.text).map_or((0, 0), |stamp| {
                    let (day, millis) = dates::to_julian(&stamp);
                    (day, millis)
                });
                relate((le_u32(bytes, 0), le_u32(bytes, 4)), sample, rel)
            }
            b'D' | b'T' => {
                let time = field.kind == b'T';
                let format = if time { &formats.time } else { &formats.date };
                let sample = stamp_digits(&self.text, format, time);
                let value: Vec<char> = bytes.iter().map(|&b| char::from(b)).collect();
                relate_text(&value, &sample, rel, masks)
            }
            _ => {
                let value: Vec<char> = text(bytes).trim_end_matches([' ', '\0']).chars().collect();
                let sample: Vec<char> = self.text.chars().collect();
                relate_text(&value, &sample, rel, masks)
            }
        }
    }
}

#[cfg(test)]
#[path = "find_tests.rs"]
mod tests;
