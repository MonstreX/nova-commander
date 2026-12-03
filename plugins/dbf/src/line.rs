//! The edit line Enter puts over a cell (LookDBF's `EditField`: a FAR dialog's one edit line there):
//! the value as LookDBF edits it, "unchanged" until a key changes it (the first character typed then
//! replaces it, as FAR's), a date's or a date-time's mask keeping its separators and taking digits
//! only, scrolled to the cursor in the cell's width.

/// An edit line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditLine {
    pub text: Vec<char>,
    pub cursor: usize,
    /// The first character shown.
    pub offset: usize,
    /// As it came: shown in the "unchanged" colour, replaced by a character typed.
    pub unchanged: bool,
    /// A mask: where a digit goes (the rest fixed, the line's length fixed).
    pub mask: Option<Vec<bool>>,
    /// The mask's characters (its separators).
    template: Vec<char>,
    /// The longest text (the field's width).
    pub max: usize,
}

/// What a key did to the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKey {
    Changed,
    Nothing,
    Accept,
    Cancel,
}

impl EditLine {
    /// `text` in a line of at most `max` characters; `mask` a template whose digits mark where digits
    /// go (`dd/mm/yyyy` shown for a sample date).
    pub fn new(text: &str, max: usize, mask: Option<&str>) -> Self {
        let template: Vec<char> = mask.unwrap_or("").chars().collect();
        let mask: Option<Vec<bool>> =
            mask.map(|_| template.iter().map(char::is_ascii_digit).collect());
        let mut text: Vec<char> = text.chars().take(max.max(1)).collect();
        if let Some(mask) = &mask {
            text = mask_template(mask, &template, &text);
        }
        Self {
            text,
            cursor: 0,
            offset: 0,
            unchanged: true,
            mask,
            template,
            max,
        }
    }

    /// The text typed.
    pub fn value(&self) -> String {
        self.text.iter().collect()
    }

    fn editable(&self, at: usize) -> bool {
        self.mask
            .as_ref()
            .is_none_or(|mask| mask.get(at).copied().unwrap_or(false))
    }

    /// The next place a digit goes from `at` on (a mask's), else `at`.
    fn skip_fixed(&self, at: usize, forward: bool) -> usize {
        let Some(mask) = &self.mask else {
            return at;
        };
        let mut at = at;
        while at < mask.len() && !mask[at] {
            if forward {
                at += 1;
            } else if at == 0 {
                break;
            } else {
                at -= 1;
            }
        }
        at.min(mask.len().saturating_sub(1))
    }

    /// A key by its name, `ch` the character it types.
    pub fn key(&mut self, name: &str, ch: Option<char>) -> LineKey {
        let len = self.text.len();
        let changed = match name {
            "Enter" => return LineKey::Accept,
            "Esc" => return LineKey::Cancel,
            "Left" => {
                self.cursor = self.cursor.saturating_sub(1);
                self.cursor = self.skip_fixed(self.cursor, false);
                true
            }
            "Right" => {
                self.cursor = (self.cursor + 1).min(self.limit());
                self.cursor = self.skip_fixed(self.cursor, true);
                true
            }
            "Home" => {
                self.cursor = self.skip_fixed(0, true);
                true
            }
            "End" => {
                self.cursor = if self.mask.is_some() {
                    len.saturating_sub(1)
                } else {
                    len
                };
                true
            }
            "BS" => self.back_space(),
            "Del" => self.delete(),
            "Ctrl+Y" => {
                self.clear();
                true
            }
            _ => match ch.filter(|ch| !ch.is_control()) {
                Some(ch) => self.type_char(ch),
                None => return LineKey::Nothing,
            },
        };
        if !changed {
            return LineKey::Nothing;
        }
        self.unchanged = false;
        LineKey::Changed
    }

    /// Where the cursor may go: after the text, the line's end for a mask.
    fn limit(&self) -> usize {
        match &self.mask {
            Some(mask) => mask.len().saturating_sub(1),
            None => self.text.len(),
        }
    }

    fn clear(&mut self) {
        match &self.mask {
            Some(mask) => self.text = mask_template(mask, &self.template, &[]),
            None => self.text.clear(),
        }
        self.cursor = self.skip_fixed(0, true);
    }

    fn type_char(&mut self, ch: char) -> bool {
        if self.unchanged {
            self.clear();
        }
        if self.mask.is_some() {
            if !ch.is_ascii_digit() || !self.editable(self.cursor) {
                return false;
            }
            self.text[self.cursor] = ch;
            self.cursor = self.skip_fixed((self.cursor + 1).min(self.limit()), true);
            return true;
        }
        if self.text.len() >= self.max {
            return false;
        }
        self.text.insert(self.cursor, ch);
        self.cursor += 1;
        true
    }

    fn back_space(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        if self.mask.is_some() {
            let at = self.skip_fixed(self.cursor - 1, false);
            if self.editable(at) {
                self.text[at] = ' ';
                self.cursor = at;
            }
            return true;
        }
        self.cursor -= 1;
        self.text.remove(self.cursor);
        true
    }

    fn delete(&mut self) -> bool {
        if self.mask.is_some() {
            if self.editable(self.cursor) {
                self.text[self.cursor] = ' ';
            }
            return true;
        }
        if self.cursor >= self.text.len() {
            return false;
        }
        self.text.remove(self.cursor);
        true
    }

    /// The line in `width` cells: its characters from the first shown, the cursor's column.
    pub fn shown(&mut self, width: usize) -> (String, usize) {
        let width = width.max(1);
        if self.cursor < self.offset {
            self.offset = self.cursor;
        }
        if self.cursor >= self.offset + width {
            self.offset = self.cursor + 1 - width;
        }
        let text: String = self.text.iter().skip(self.offset).take(width).collect();
        (text, self.cursor - self.offset)
    }
}

/// A mask's line: `text`'s digits at the digits' places (blanks where it has none), the template's
/// separators between them.
fn mask_template(mask: &[bool], template: &[char], text: &[char]) -> Vec<char> {
    (0..mask.len())
        .map(|at| {
            let ch = text.get(at).copied().unwrap_or(' ');
            match (mask[at], ch.is_ascii_digit()) {
                (true, true) => ch,
                (true, false) => ' ',
                (false, _) => template[at],
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "line_tests.rs"]
mod tests;
