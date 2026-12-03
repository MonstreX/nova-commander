//! PictureView's templates of the title and the quick view's lines (`TemplatePrint`): `\` and a letter
//! print a fact - `\B` bits (`\B0` decoded), `\C` compression, `\D` decoder, `\E` timings, `\F` format,
//! `\H` / `\W` height and width (`\H0`, `\W0` decoded), `\I` the file's number of those shown, `\M`
//! comments, `\N` the name (`\NLnn` cut to nn characters, 12 to 127, the extension kept), `\P` the page
//! of the pages, `\Q` the folder, `\R` the display, `\T` the decoding's time, `\Z` the zoom, `\\` a
//! backslash; `\{X...\}` shows its text only when the fact X is there (C F I M P S T W; S: the file
//! marked), a lower-case letter only when it is not; they nest.

/// What a template tells.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// The picture is still decoding: its numbers are `?`.
    pub decoding: bool,
    pub name: String,
    pub folder: String,
    pub width: u32,
    pub height: u32,
    pub bits: u16,
    pub format: String,
    pub compression: String,
    pub comments: String,
    /// The page shown from 0, and how many.
    pub page: usize,
    pub pages: usize,
    /// An animation's frames are no pages to show.
    pub animated: bool,
    pub zoom: u32,
    pub millis: u64,
    /// The file's number among those shown (from 1) and how many.
    pub index: usize,
    pub count: usize,
    pub marked: bool,
    /// The display's name (none: cells).
    pub display: &'static str,
}

/// The decoder's name, and the display's when none is told.
const DECODER: &str = "image";
const DISPLAY: &str = "cells";

impl Facts {
    /// Whether the fact a condition's letter names is there.
    fn has(&self, letter: char) -> bool {
        match letter.to_ascii_uppercase() {
            'C' => !self.compression.is_empty(),
            'F' => !self.format.is_empty(),
            'I' => !self.decoding && self.count > 1,
            'M' => !self.comments.is_empty(),
            'P' => self.pages > 1,
            'T' => !self.decoding,
            'S' => self.marked,
            'W' => self.width > 0,
            _ => false,
        }
    }

    fn pages_text(&self) -> String {
        if self.animated {
            format!("~{}", self.pages)
        } else {
            format!("{}/{}", self.page + 1, self.pages)
        }
    }
}

/// `name` cut to `limit` characters (12 to 127), its extension kept, the cut marked by `…`.
pub fn cut_name(name: &str, limit: usize) -> String {
    let limit = limit.clamp(12, 127);
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= limit {
        return name.to_string();
    }
    let ext: Vec<char> = name
        .rfind('.')
        .map_or_else(Vec::new, |dot| name[dot + 1..].chars().collect());
    let keep = if ext.is_empty() || ext.len() > limit - 2 {
        limit - 1
    } else {
        limit - ext.len() - 1
    };
    let mut cut: String = chars[..keep].iter().collect();
    cut.push('…');
    if !ext.is_empty() && ext.len() <= limit - 2 {
        cut.extend(ext);
    }
    cut
}

/// The text after a condition that does not hold: past its matching `\}`.
fn skip_condition(chars: &[char], mut at: usize) -> usize {
    let mut level = 1;
    while at < chars.len() && level > 0 {
        if chars[at] == '\\' && at + 1 < chars.len() {
            match chars[at + 1] {
                '}' => level -= 1,
                '{' => level += 1,
                _ => {}
            }
            at += 2;
        } else {
            at += 1;
        }
    }
    at
}

/// The digits at `at`, and where they end.
fn number_at(chars: &[char], mut at: usize) -> (Option<usize>, usize) {
    let start = at;
    while at < chars.len() && chars[at].is_ascii_digit() {
        at += 1;
    }
    let text: String = chars[start..at].iter().collect();
    (text.parse().ok(), at)
}

/// `template` with the facts in it.
pub fn print(template: &str, facts: &Facts) -> String {
    let chars: Vec<char> = template.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    while at < chars.len() {
        let ch = chars[at];
        at += 1;
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let Some(&code) = chars.get(at) else {
            break;
        };
        at += 1;
        if code != '{' {
            at = put_fact(code, (&chars, at), facts, &mut out);
            continue;
        }
        let Some(&letter) = chars.get(at) else {
            break;
        };
        at += 1;
        if facts.has(letter) == letter.is_ascii_lowercase() {
            at = skip_condition(&chars, at);
        }
    }
    out
}

/// The fact `\code` put out, the template read on from `at`; where it goes on.
fn put_fact(
    code: char,
    (chars, mut at): (&[char], usize),
    facts: &Facts,
    out: &mut String,
) -> usize {
    let unknown = |value: String| {
        if facts.decoding {
            "?".to_string()
        } else {
            value
        }
    };
    let text = match code {
        '\\' => "\\".to_string(),
        'B' | 'H' | 'W' => {
            if chars.get(at) == Some(&'0') {
                at += 1;
            }
            let value = match code {
                'B' => u32::from(facts.bits),
                'H' => facts.height,
                _ => facts.width,
            };
            value.to_string()
        }
        'C' => facts.compression.clone(),
        'D' => DECODER.to_string(),
        'F' => facts.format.clone(),
        'M' => facts.comments.clone(),
        'R' if facts.display.is_empty() => DISPLAY.to_string(),
        'R' => facts.display.to_string(),
        'Q' => facts.folder.clone(),
        'I' if facts.has('I') => format!("{}/{}", facts.index, facts.count),
        'I' => "?/?".to_string(),
        'N' if chars.get(at) == Some(&'L') => {
            let (limit, end) = number_at(chars, at + 1);
            at = end;
            cut_name(&facts.name, limit.unwrap_or(12))
        }
        'N' => facts.name.clone(),
        'P' => facts.pages_text(),
        'T' => unknown(facts.millis.to_string()),
        'E' => unknown(format!("{}+0+0+0", facts.millis)),
        'Z' => unknown(facts.zoom.to_string()),
        // `\}` ends a condition that held; another letter prints nothing.
        _ => String::new(),
    };
    out.push_str(&text);
    at
}

#[cfg(test)]
#[path = "template_tests.rs"]
mod tests;
