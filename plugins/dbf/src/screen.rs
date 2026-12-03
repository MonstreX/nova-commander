//! The table's window drawn as LookDBF draws it (`ShowStatus`, `ShowPage`, `ShowCur`, `KeyShow`): the
//! status line, the fields' names, the records, the key bar; its 19 colours as theme roles.

use nc_plugin_sdk::{Frame, Style, msg};

use crate::look::{Look, digits};
use crate::value;

/// LookDBF's colours in its order (`at[0..19]`, the configuration's a-s): each its theme name
/// (`plugins.dbf.<name>`) and LookDBF's default.
pub const COLORS: [(&str, &str); 19] = [
    ("key_numbers", "lightgray on black"),
    ("key_names", "black on cyan"),
    ("headers", "white on blue"),
    ("text", "lightcyan on blue"),
    ("current_record", "black on cyan"),
    ("current_field", "lightcyan on red"),
    ("marked", "yellow on blue"),
    ("marked_current_record", "yellow on cyan"),
    ("marked_current_field", "yellow on red"),
    ("file_name", "black on cyan"),
    ("code_page", "black on cyan"),
    ("search", "blue on cyan"),
    ("field_numbers", "lightcyan on cyan"),
    ("record_numbers", "black on cyan"),
    ("marked_count", "yellow on cyan"),
    ("hidden_count", "lightcyan on cyan"),
    ("edit_unchanged", "darkgray on lightgray"),
    ("edit_text", "lightcyan on magenta"),
    ("edit_marked", "yellow on magenta"),
];

/// The colours by their place in [`COLORS`].
pub mod role {
    pub const KEY_NUMBERS: usize = 0;
    pub const KEY_NAMES: usize = 1;
    pub const HEADERS: usize = 2;
    pub const TEXT: usize = 3;
    pub const CURRENT_RECORD: usize = 4;
    pub const CURRENT_FIELD: usize = 5;
    pub const MARKED: usize = 6;
    pub const MARKED_CURRENT_RECORD: usize = 7;
    pub const MARKED_CURRENT_FIELD: usize = 8;
    pub const FILE_NAME: usize = 9;
    pub const CODE_PAGE: usize = 10;
    pub const SEARCH: usize = 11;
    pub const FIELD_NUMBERS: usize = 12;
    pub const RECORD_NUMBERS: usize = 13;
    pub const MARKED_COUNT: usize = 14;
    pub const HIDDEN_COUNT: usize = 15;
    pub const EDIT_UNCHANGED: usize = 16;
    pub const EDIT_TEXT: usize = 17;
    pub const EDIT_MARKED: usize = 18;
}

/// Between columns (LookDBF's `DefExpSep`, 0xB3 of the OEM page).
pub const SEPARATOR: char = '│';

/// A row being drawn: its characters and their colours (LookDBF's `VBuf` row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub chars: Vec<char>,
    pub roles: Vec<usize>,
}

impl Line {
    pub fn new(width: usize, role: usize) -> Self {
        Self {
            chars: vec![' '; width],
            roles: vec![role; width],
        }
    }

    fn width(&self) -> usize {
        self.chars.len()
    }

    /// `text` from `x`, `len` cells (its length when none) padded, cut at the edge; `role` its colour
    /// when given (LookDBF's `ShowStr`).
    pub fn put(&mut self, x: usize, text: &str, len: Option<usize>, role: Option<usize>) {
        let mut chars = text.chars();
        let len = len.unwrap_or_else(|| text.chars().count());
        for at in x..(x + len).min(self.width()) {
            self.chars[at] = chars.next().unwrap_or(' ');
            if let Some(role) = role {
                self.roles[at] = role;
            }
        }
    }

    /// `text` from `x` in `len` cells, the last one the separator when it fits (LookDBF's `ShowStrI`).
    pub fn cell(&mut self, x: usize, text: &str, len: usize) {
        if x >= self.width() || len == 0 {
            return;
        }
        self.put(x, text, Some(len), None);
        if x + len <= self.width() {
            self.chars[x + len - 1] = SEPARATOR;
        }
    }

    /// `len` cells from `x` in `role` (LookDBF's `AttrLine`).
    pub fn paint(&mut self, x: usize, len: usize, role: usize) {
        for at in x..(x + len).min(self.width()) {
            self.roles[at] = role;
        }
    }

    /// `text` right-aligned in `len` cells from `x`.
    fn right(&mut self, x: usize, text: &str, len: usize, role: usize) {
        self.put(x, &format!("{text:>len$}"), Some(len), Some(role));
    }

    fn flush(&self, frame: &mut Frame<'_>, y: usize) {
        let Ok(y) = u16::try_from(y) else {
            return;
        };
        for (x, (&ch, &role)) in self.chars.iter().zip(&self.roles).enumerate() {
            if let Ok(x) = u16::try_from(x) {
                frame.put(x, y, ch, Style::role(role));
            }
        }
    }
}

impl Look {
    /// The window's rows top to bottom.
    pub fn lines(&mut self) -> Vec<Line> {
        let mut lines = vec![self.status_line(), self.header_line()];
        lines.extend(self.record_lines());
        lines.push(self.key_line());
        self.paint_edit(&mut lines);
        lines.truncate(self.height);
        lines
    }

    /// Enter's line over its cell: "unchanged" as it came, then the edit's colour (a marked record's
    /// its own; LookDBF's `DiField`).
    fn paint_edit(&mut self, lines: &mut [Line]) {
        let Some((x, y, text, _)) = self.edit_shown() else {
            return;
        };
        let Some(edit) = &self.edit else {
            return;
        };
        let role = if edit.line.unchanged {
            role::EDIT_UNCHANGED
        } else if self.records.is_marked(edit.record) {
            role::EDIT_MARKED
        } else {
            role::EDIT_TEXT
        };
        let width = self
            .columns
            .shown
            .get(edit.column)
            .map_or(1, |c| c.width - 1);
        if let Some(line) = lines.get_mut(y) {
            line.put(x, &text, Some(width), Some(role));
        }
    }

    /// The edit line's cursor (none without one).
    pub fn cursor(&mut self) -> Option<(u16, u16)> {
        let (_, y, _, x) = self.edit_shown()?;
        Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?))
    }

    /// The window drawn into `frame`.
    pub fn draw(&mut self, frame: &mut Frame<'_>) {
        for (y, line) in self.lines().iter().enumerate() {
            line.flush(frame, y);
        }
    }

    /// The status line (LookDBF's `ShowStatus`): `name Win marked hidden  A!<search>  col/cols
    /// record/records`.
    fn status_line(&self) -> Line {
        let width = self.width;
        let mut line = Line::new(width, role::FILE_NAME);
        let w_rec = self.number_width();
        let w_col = digits(self.fields.len() as u64);
        let numbers = w_rec * 2 + 2 + w_col * 2 + 1;
        // A long name leaves the search half the line (LookDBF's shows it whole, over the rest).
        let room = (width.saturating_sub(numbers + w_rec + w_col + 12))
            .min(width / 2)
            .max(8);
        let name = cut_left(&self.name, room);
        line.put(1, &name, None, None);
        let x_code = name.chars().count() + 2;
        line.put(x_code, self.coding.label(), Some(3), Some(role::CODE_PAGE));
        let x_rec = width.saturating_sub(w_rec * 2 + 1);
        let x_col = x_rec.saturating_sub(1 + w_col * 2);
        let record = self.records.current().unwrap_or(0);
        line.right(x_rec, &record.to_string(), w_rec, role::RECORD_NUMBERS);
        line.put(x_rec + w_rec, "/", None, Some(role::RECORD_NUMBERS));
        let count = self.table.count.to_string();
        line.put(
            width.saturating_sub(w_rec),
            &count,
            None,
            Some(role::RECORD_NUMBERS),
        );
        let column = self.columns.current().map_or(0, |c| c.field + 1);
        line.right(x_col, &column.to_string(), w_col, role::FIELD_NUMBERS);
        let total = format!("/{}", self.fields.len());
        line.put(x_col + w_col, &total, None, Some(role::FIELD_NUMBERS));
        let marked = self.records.marked();
        if marked > 0 {
            line.right(x_code + 3, &marked.to_string(), w_rec, role::MARKED_COUNT);
        }
        let hidden = self.columns.hidden.len();
        if hidden > 0 {
            let x = x_code + 3 + w_rec;
            line.right(x, &hidden.to_string(), w_col, role::HIDDEN_COUNT);
        }
        let x_find = x_code + w_rec + w_col + 4;
        let find_max = x_col.saturating_sub(x_find + 1);
        if find_max > 3 {
            let mut search: Vec<char> = self.search_label().chars().collect();
            if search.len() > find_max {
                search.truncate(find_max);
                search[find_max - 3..].fill('.');
            }
            let x = x_find + (find_max - search.len()) / 2;
            let search: String = search.into_iter().collect();
            line.put(x, &search, None, Some(role::SEARCH));
        }
        line
    }

    /// The fields' names (LookDBF's `ShowPage`, its first row): `*`, then each column's name, an arrow
    /// at a side where its value is scrolled out of the column.
    fn header_line(&self) -> Line {
        let mut line = Line::new(self.width, role::HEADERS);
        let lead = self.lead();
        line.cell(0, &"*".repeat(lead - 1), lead);
        for (index, start) in self.columns.on_screen() {
            let column = &self.columns.shown[index];
            let x = lead + start;
            line.cell(x + 1, &self.text(&column.name), column.width - 1);
            if column.pos > 0 {
                line.put(x, "←", None, None);
            }
            if column.width - 1 < column.value_width.saturating_sub(column.pos) {
                line.put(x + column.width - 2, "→", None, None);
            }
        }
        line
    }

    /// The records' rows, then blank ones to the key bar.
    fn record_lines(&mut self) -> Vec<Line> {
        let page = self.page();
        let shown = self.records.shown();
        let mut lines: Vec<Line> = (shown.iter().enumerate())
            .map(|(row, &number)| self.record_line(row, number))
            .collect();
        lines.resize(page, Line::new(self.width, role::TEXT));
        lines
    }

    fn record_line(&mut self, row: usize, number: u32) -> Line {
        let marked = self.records.is_marked(number);
        let mut line = Line::new(self.width, if marked { role::MARKED } else { role::TEXT });
        let record = self.record(number).unwrap_or_default();
        let flag = if record.first() == Some(&crate::table::DELETED) {
            '*'
        } else {
            ' '
        };
        let lead = self.lead();
        let start = if self.options.line_nums {
            format!("{number:>w$}{flag}", w = self.number_width())
        } else {
            flag.to_string()
        };
        line.cell(0, &start, lead);
        for (index, x) in self.columns.on_screen() {
            let column = &self.columns.shown[index];
            let Some(field) = self.field_of(index) else {
                continue;
            };
            let shown = if record.is_empty() {
                Vec::new()
            } else {
                value::shown(field, &record, self.table.null_flags, &self.formats, true)
            };
            let text = if field.is_char() {
                self.text(&shown)
            } else {
                String::from_utf8_lossy(&shown).into_owned()
            };
            let text: String = text.chars().skip(column.pos).collect();
            line.cell(lead + x, &text, column.width);
        }
        if row == self.records.row {
            self.paint_cursor(&mut line, marked);
        }
        line
    }

    /// The cursor's row and field (LookDBF's `ShowCur`).
    fn paint_cursor(&self, line: &mut Line, marked: bool) {
        let (record, field) = if marked {
            (role::MARKED_CURRENT_RECORD, role::MARKED_CURRENT_FIELD)
        } else {
            (role::CURRENT_RECORD, role::CURRENT_FIELD)
        };
        line.paint(0, self.width, record);
        if let Some(column) = self.columns.current() {
            let len = (column.width - 1).min(column.value_width);
            line.paint(self.lead() + self.columns.x(), len, field);
        }
    }

    /// The key bar (LookDBF's `KeyShow`): the keys' numbers every eight columns, their names after.
    fn key_line(&self) -> Line {
        let mut line = Line::new(self.width, role::KEY_NAMES);
        for key in 0..10 {
            line.paint(key * 8, 2, role::KEY_NUMBERS);
            let number = if key < 9 {
                format!(" {}", key + 1)
            } else {
                "10".to_string()
            };
            line.put(key * 8, &number, None, None);
        }
        let marks = self.records.marked() > 0;
        let f5 = match (marks, self.records.marked_only()) {
            (false, _) => "",
            (true, true) => msg!(BarAll, "All").text(),
            (true, false) => msg!(BarSelect, "Select").text(),
        };
        let names = [
            msg!(BarHelp, "Help").text(),
            msg!(BarInfo, "Info").text(),
            msg!(BarMore, "More").text(),
            msg!(BarEdit, "Edit").text(),
            f5,
            msg!(BarSum, "Sum").text(),
            msg!(BarSearch, "Search").text(),
            self.coding.other(),
            msg!(BarExport, "Export").text(),
            msg!(BarExit, "Exit").text(),
        ];
        for (key, name) in names.iter().enumerate() {
            line.put(key * 8 + 2, name, Some(6), None);
        }
        line
    }
}

/// `text` cut to `len` characters at its start, `...` in front.
fn cut_left(text: &str, len: usize) -> String {
    let count = text.chars().count();
    if count <= len {
        return text.to_string();
    }
    let kept: String = text.chars().skip(count - len + 3).collect();
    format!("...{kept}")
}

#[cfg(test)]
#[path = "screen_tests.rs"]
mod tests;
