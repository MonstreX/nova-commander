//! A topic laid out at a width, as FAR's `Help::ReadHelp`: the `$` lines right after the topic's
//! name stay at the top; a line starting with a blank starts a paragraph and the lines after it join
//! it, wrapped at the last blank that fits (never inside a link's text); an empty line ends one;
//! `@-` / `@+` turn the joining off and on (each line then as it is); `@=` draws a line across;
//! `CtrlStartPosChar` (`^<wrap>`) sets where a paragraph's next lines start; a highlight cut by a
//! wrap goes on on the next line (FAR's `HighlightsCorrection`). The lines keep their marks (`#`,
//! `~text~@Topic@`, a leading `^`) for `line` to read.

use super::file::{HelpFile, Options, topic_name};
use super::line::{self, Row};

/// A topic laid out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The lines at the top that do not scroll (FAR's `FixCount`), the first of `lines`.
    pub fixed: usize,
    /// The lines laid out, with their marks.
    pub lines: Vec<String>,
    /// The width they were laid out at.
    pub width: usize,
    pub(super) color_char: Option<char>,
}

impl Page {
    pub(super) fn new(
        lines: Vec<String>,
        fixed: usize,
        width: usize,
        color_char: Option<char>,
    ) -> Self {
        Self {
            fixed,
            lines,
            width,
            color_char,
        }
    }

    /// No lines (a window with no topic shown yet).
    pub fn empty() -> Self {
        Self::new(Vec::new(), 0, 0, None)
    }

    /// Each line as it is shown: where it starts (a `^` line centred) and its pieces, a colour going
    /// on from one line to the next as FAR's `CurColor`.
    pub fn rows(&self) -> Vec<Row> {
        let mut color = None;
        (self.lines.iter())
            .map(|text| line::row(text, self.width, self.color_char, &mut color))
            .collect()
    }
}

impl HelpFile {
    /// `topic` (an alias's too, any case) laid out at `width` (the window's inner width, FAR's
    /// `CanvasWidth`); none when the file has no such topic.
    pub fn page(&self, topic: &str, width: usize) -> Option<Page> {
        let wanted = self.resolve(topic);
        let start = (self.lines.iter()).position(|line| {
            topic_name(line).is_some_and(|name| name.eq_ignore_ascii_case(&wanted))
        })?;
        let mut layout = Layout::new(&self.options, width);
        layout.prev = Some('@');
        layout.near_topic = true;
        let mut next_topic = false;
        for raw in &self.lines[start + 1..] {
            let text = layout.prepare(raw);
            if let Some(mark) = text.strip_prefix('@') {
                match mark {
                    "+" => layout.formatting(true),
                    "-" => layout.formatting(false),
                    _ if mark.starts_with('=') => {
                        layout.draw_line = Some(mark.chars().nth(1));
                        layout.prev = None;
                        layout.feed(&text);
                    }
                    _ => {
                        next_topic = true;
                        break;
                    }
                }
                continue;
            }
            layout.feed(&text);
        }
        Some(layout.finish(next_topic))
    }
}

/// What a pass over a line ends in (FAR's loop: `continue`, the loop's end, `RepeatLastLine`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pass {
    /// The line is taken; the line before stays the one the next is told by.
    Taken,
    /// The line is taken and is the one the next is told by.
    Done,
    /// The paragraph was too long: wrapped once, the same line to be taken again.
    Again,
}

/// FAR's `ReadHelp` state.
struct Layout<'a> {
    options: &'a Options,
    width: usize,
    lines: Vec<String>,
    fixed: usize,
    /// The paragraph being joined (FAR's `strSplitLine`).
    split: String,
    start_pos: usize,
    last_start_pos: usize,
    formatting: bool,
    near_topic: bool,
    /// The first character of the line before (FAR's `PrevSymbol`).
    prev: Option<char>,
    /// `@=` waiting for its line, with its character.
    draw_line: Option<Option<char>>,
}

impl<'a> Layout<'a> {
    fn new(options: &'a Options, width: usize) -> Self {
        Self {
            options,
            width,
            lines: Vec::new(),
            fixed: 0,
            split: String::new(),
            start_pos: 0,
            last_start_pos: 0,
            formatting: true,
            near_topic: false,
            prev: None,
            draw_line: None,
        }
    }

    fn len(&self, text: &str) -> usize {
        line::shown_len(text, self.options.color_char)
    }

    /// A line read: its tabs to the tab stops, its end trimmed, its `^<wrap>` taken as the place
    /// a paragraph's next lines start at, a highlight cut short closed.
    fn prepare(&mut self, raw: &str) -> String {
        let mut text = String::new();
        let mut column = 0;
        for ch in raw.chars() {
            if ch == '\t' {
                let size = self.options.tab_size.max(1);
                let spaces = size - column % size;
                text.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            } else {
                text.push(ch);
                column += 1;
            }
        }
        let mut text = text.trim_end().to_string();
        if let Some(mark) = self.options.start_pos.as_deref()
            && let Some(at) = text.find(mark)
        {
            self.last_start_pos = self.len(&text[..at]);
            text.replace_range(at..at + mark.len(), "");
        }
        correct_highlight(&mut text);
        text
    }

    fn formatting(&mut self, on: bool) {
        self.formatting = on;
        self.prev = None;
    }

    /// A line of the topic, taken again while its paragraph is too long.
    fn feed(&mut self, text: &str) {
        loop {
            let pass = self.pass(text);
            if pass != Pass::Taken {
                self.prev = text.chars().next();
            }
            if pass != Pass::Again {
                break;
            }
        }
    }

    fn add(&mut self, text: &str) {
        let pad = match self.start_pos {
            0 => 0,
            pos if text.starts_with(' ') => pos - 1,
            pos => pos,
        };
        self.lines.push(format!("{}{text}", " ".repeat(pad)));
    }

    fn pass(&mut self, text: &str) -> Pass {
        let room = self.width.saturating_sub(self.start_pos);
        let fixed_line = text.starts_with('$') && matches!(self.prev, Some('$' | '@'));
        if !(fixed_line && self.near_topic) {
            self.near_topic = false;
        }
        if self.near_topic {
            self.start_pos = 0;
            self.last_start_pos = 0;
            self.add(&text[1..]);
            self.fixed += 1;
            return Pass::Done;
        }
        let mut again = false;
        if text.is_empty() || !self.formatting {
            if !self.split.is_empty() {
                if self.len(&self.split) < room {
                    let split = std::mem::take(&mut self.split);
                    self.add(&split);
                    if self.len(text) < room {
                        self.add(text);
                        self.last_start_pos = 0;
                        self.start_pos = 0;
                        return Pass::Taken;
                    }
                } else {
                    again = true;
                }
            } else if self.len(text) < room {
                self.add(text);
                return Pass::Taken;
            }
        }
        if text.starts_with([' ', '\t']) && self.formatting {
            if self.len(&self.split) < room {
                if !self.split.is_empty() {
                    let split = std::mem::take(&mut self.split);
                    self.add(&split);
                    self.start_pos = 0;
                }
                self.split = text.to_string();
                return Pass::Taken;
            }
            again = true;
        }
        if let Some(ch) = self.draw_line.take() {
            if !self.split.is_empty() {
                let split = std::mem::take(&mut self.split);
                self.add(&split);
                self.start_pos = 0;
            }
            let rule = rule_line(ch, self.width);
            self.add(&rule);
            return Pass::Taken;
        }
        if !again {
            if !self.split.is_empty() {
                self.split.push(' ');
            }
            self.split.push_str(text);
        }
        if self.len(&self.split) < room {
            return Pass::Taken;
        }
        self.wrap(room);
        if again { Pass::Again } else { Pass::Done }
    }

    /// The paragraph cut at its last blank that leaves a part shorter than `room`, outside a
    /// link's text; the rest starts with a blank. None such: the whole paragraph a line.
    fn wrap(&mut self, room: usize) {
        let chars: Vec<char> = self.split.chars().collect();
        let mut at = chars.len().saturating_sub(1);
        while at > 0 {
            if chars[at] == '~' && chars[at - 1] == '~' {
                at -= 1;
            } else if chars[at] == '~' {
                at -= 1;
                while at > 0 && chars[at] != '~' {
                    at -= 1;
                }
            } else if chars[at] == ' ' {
                let first: String = chars[..at].iter().collect();
                if self.len(&first) < room {
                    self.add(&first);
                    let mut rest = String::from(" ");
                    rest.extend(&chars[at + 1..]);
                    correct_highlight(&mut rest);
                    self.split = rest;
                    self.start_pos = self.last_start_pos;
                    return;
                }
            }
            at = at.saturating_sub(1);
        }
        let split = std::mem::take(&mut self.split);
        self.add(&split);
    }

    /// The topic's end: what is left of the paragraph laid out. At the next topic as an empty line
    /// would (FAR's `BreakProcess`); at the file's end the paragraph wrapped while it is as wide as
    /// the window.
    fn finish(mut self, next_topic: bool) -> Page {
        if next_topic {
            while !self.split.is_empty() {
                self.feed("");
            }
        } else {
            while self.len(&self.split) >= self.width {
                let before = self.split.clone();
                self.wrap(self.width.saturating_sub(self.start_pos));
                if self.split == before || self.split.is_empty() {
                    break;
                }
            }
            if !self.split.is_empty() {
                let split = std::mem::take(&mut self.split);
                self.add(&split);
            }
        }
        Page::new(self.lines, self.fixed, self.width, self.options.color_char)
    }
}

/// A highlight a line leaves open is closed at its start instead (FAR's `HighlightsCorrection`: an
/// odd number of `#`, the line no `$` one).
fn correct_highlight(text: &mut String) {
    if text.matches('#').count() % 2 == 1 && !text.starts_with('$') {
        text.insert(0, '#');
    }
}

/// `@=`'s line across the width: its character (`─` when none), a blank at each end; a mark
/// character doubled so it shows as itself.
fn rule_line(ch: Option<char>, width: usize) -> String {
    let ch = ch.unwrap_or('─');
    let one = match ch {
        '@' | '~' | '#' => format!("{ch}{ch}"),
        _ => ch.to_string(),
    };
    format!(" {} ", one.repeat(width.saturating_sub(2)))
}
