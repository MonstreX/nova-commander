//! A laid-out line read as FAR's `Help::OutString` and `FastParseLine` read it: `#` turns the
//! highlight on and off, `~text~@Topic@` is a link (`@@` in a topic is `@`), `~~`, `##`, `@@` and a
//! doubled colour character are the characters themselves, `\hh` (the file's colour character and
//! two hex digits: a console colour, its background the high digit) colours what follows, `\-` back
//! to the text's colour; a leading `^` centres the line.

/// How a piece of a line is drawn (FAR's `COL_HELPTEXT`, `COL_HELPHIGHLIGHTTEXT`, `COL_HELPTOPIC`, a
/// `\hh` colour).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Text,
    Highlight,
    Link,
    /// A console colour: the foreground the low four bits, the background the high four.
    Color(u8),
}

/// A piece of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
    /// A link's topic.
    pub topic: Option<String>,
}

/// A line as it is shown: the column it starts at and its pieces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub x: usize,
    pub spans: Vec<Span>,
}

/// A link of a page: its row, its columns (`start..end`) and its topic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub row: usize,
    pub start: usize,
    pub end: usize,
    pub topic: String,
}

/// The columns `text` takes, without its marks (FAR's `StringLen`).
pub fn shown_len(text: &str, color_char: Option<char>) -> usize {
    let mut color = None;
    (spans(text, color_char, &mut color).iter())
        .map(|span| span.text.chars().count())
        .sum()
}

/// `text`'s pieces; `color` the colour it starts in and the one it leaves.
pub fn spans(text: &str, color_char: Option<char>, color: &mut Option<u8>) -> Vec<Span> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut out = String::new();
    let (mut highlight, mut in_link) = (false, false);
    let mut at = 0;
    let doubled = |ch: char| matches!(ch, '~' | '#' | '@') || Some(ch) == color_char;
    loop {
        if at + 1 < chars.len() && chars[at] == chars[at + 1] && doubled(chars[at]) {
            out.push(chars[at]);
            at += 2;
            continue;
        }
        let ends = at >= chars.len()
            || chars[at] == '~'
            || ((chars[at] == '#' || Some(chars[at]) == color_char) && !in_link);
        if ends {
            let mut topic = None;
            let style = if in_link {
                if chars.get(at + 1) == Some(&'@') {
                    let (name, rest) = skip_link(&chars, at + 2);
                    topic = Some(name);
                    at = rest;
                    in_link = false;
                }
                Style::Link
            } else if highlight {
                Style::Highlight
            } else {
                color.map_or(Style::Text, Style::Color)
            };
            if !out.is_empty() || topic.is_some() {
                found.push(Span {
                    text: std::mem::take(&mut out),
                    style,
                    topic,
                });
            }
        }
        let Some(&ch) = chars.get(at) else {
            break;
        };
        match ch {
            '~' => {
                in_link = !in_link;
                at += 1;
            }
            '@' => at = skip_link(&chars, at + 1).1,
            '#' => {
                highlight = !highlight;
                at += 1;
            }
            _ if Some(ch) == color_char => match take_color(&chars, at, color) {
                Some(next) => at = next,
                None => {
                    out.push(ch);
                    at += 1;
                }
            },
            _ => {
                out.push(ch);
                at += 1;
            }
        }
    }
    found
}

/// A colour mark at `at`: `\-` the text's colour again, `\hh` a console colour; the place after it.
/// None: no mark, the character is shown itself (FAR's `GetHelpColor` false, `OutString` prints it:
/// `C:\Windows` in a file with `CtrlColorChar=\`).
fn take_color(chars: &[char], at: usize, color: &mut Option<u8>) -> Option<usize> {
    let hex = |offset: usize| chars.get(at + offset).and_then(|ch| ch.to_digit(16));
    if chars.get(at + 1) == Some(&'-') {
        *color = None;
        return Some(at + 2);
    }
    if let (Some(high), Some(low)) = (hex(1), hex(2)) {
        *color = u8::try_from(high * 16 + low).ok();
        return Some(at + 3);
    }
    None
}

/// A link's topic from `at` to its closing `@` (`@@` in it: `@`), and the place after it (FAR's
/// `SkipLink`).
fn skip_link(chars: &[char], mut at: usize) -> (String, usize) {
    let mut name = String::new();
    loop {
        while at < chars.len() && chars[at] != '@' {
            name.push(chars[at]);
            at += 1;
        }
        if at < chars.len() {
            at += 1;
        }
        if chars.get(at) != Some(&'@') {
            break;
        }
        name.push('@');
        at += 1;
    }
    (name, at)
}

/// A laid-out line as shown at `width`: a `^` line centred (FAR's `FastShow`).
pub(super) fn row(
    text: &str,
    width: usize,
    color_char: Option<char>,
    color: &mut Option<u8>,
) -> Row {
    match text.strip_prefix('^') {
        Some(centred) => {
            let spans = spans(centred, color_char, color);
            let len: usize = (spans.iter()).map(|span| span.text.chars().count()).sum();
            Row {
                x: width.saturating_sub(len) / 2,
                spans,
            }
        }
        None => Row {
            x: 0,
            spans: spans(text, color_char, color),
        },
    }
}

/// The links of `rows`, in reading order.
pub fn links(rows: &[Row]) -> Vec<Link> {
    let mut found = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let mut column = row.x;
        for span in &row.spans {
            let len = span.text.chars().count();
            if let Some(topic) = &span.topic {
                found.push(Link {
                    row: index,
                    start: column,
                    end: column + len,
                    topic: topic.clone(),
                });
            }
            column += len;
        }
    }
    found
}
