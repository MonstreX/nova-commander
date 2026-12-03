//! A table as LookDBF's window holds it (`LOOK`): the table, its columns, the records shown with their
//! marks and the cursor, the coding its text is shown in and the options it was opened with.

use std::io;
use std::path::Path;

use nc_plugin_sdk::CodePage;

use crate::columns::Columns;
use crate::config::Config;
use crate::edit::Edit;
use crate::export::Export;
use crate::records::Records;
use crate::search::Find;
use crate::table::{Field, Table};
use crate::template::Flags;
use crate::value::{self, Formats};

/// The 256 characters of a single-byte code page, by byte.
pub type Chars = [char; 256];

/// The characters of `decoded`, the bytes 0-255 as a code page decodes them (a control character a
/// space); Latin-1 when it gave no 256 of them.
pub fn chars_of(decoded: Option<&str>) -> Chars {
    let mut chars: Chars = std::array::from_fn(|byte| char::from(byte as u8));
    if let Some(text) = decoded.filter(|text| text.chars().count() == 256) {
        for (at, ch) in text.chars().enumerate() {
            chars[at] = ch;
        }
    }
    for ch in &mut chars {
        if ch.is_control() {
            *ch = ' ';
        }
    }
    chars
}

/// The coding a table's text is shown in (LookDBF's `WinCode`, `ctsNum`): Windows' (the system's ANSI
/// page or a page chosen with Shift+F8) or DOS' (the system's OEM page); F8 the other one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coding {
    pub dos: bool,
    /// The page chosen with Shift+F8 for Windows' coding.
    pub table: Option<u32>,
}

impl Coding {
    /// As the status line shows it.
    pub fn label(self) -> &'static str {
        if self.dos {
            "DOS"
        } else if self.table.is_some() {
            "Alt"
        } else {
            "Win"
        }
    }

    /// F8's: the other one.
    pub fn other(self) -> &'static str {
        Self {
            dos: !self.dos,
            ..self
        }
        .label()
    }

    /// The page as the program's viewer and editor take it (`CODE_PAGE_ANSI`, `CODE_PAGE_OEM`, a
    /// number).
    pub fn number(self) -> u32 {
        match self.page() {
            CodePage::Ansi => nc_plugin_sdk::api::CODE_PAGE_ANSI,
            CodePage::Oem => nc_plugin_sdk::api::CODE_PAGE_OEM,
            CodePage::Number(number) => number,
        }
    }

    pub fn page(self) -> CodePage {
        if self.dos {
            CodePage::Oem
        } else {
            self.table.map_or(CodePage::Ansi, CodePage::Number)
        }
    }
}

/// The coding the language driver's id (the header's byte 29) names: true DOS' (an OEM page: 437, 850,
/// 852, 866...), false Windows' (1250-1257); none when it names none or a page both ways (0, Mac's,
/// the Far East's). Ours, not LookDBF's (it opens every table in the configuration's coding): the
/// owner after alpha.10, a DOS table no longer garbled until F8.
pub fn dos_by_language(language: u8) -> Option<bool> {
    match language {
        0x01 | 0x02 | 0x08..=0x12 | 0x14..=0x26 | 0x37 | 0x40 | 0x64..=0x6C | 0x86..=0x88 => {
            Some(true)
        }
        0x03 | 0x57..=0x59 | 0xC8..=0xCC => Some(false),
        _ => None,
    }
}

/// How a table was opened (LookDBF's command line keys and its configuration).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
    /// `/d`: DOS' coding.
    pub dos: bool,
    /// `/n`: record numbers before the records.
    pub line_nums: bool,
    /// `/m`: a memo full screen.
    pub full_memo: bool,
    /// Viewed only: no editing (from the command line without `/e`).
    pub look_only: bool,
}

impl Options {
    /// The command line's `dbf:[/d] [/e] [/n] [/m] file` (LookDBF's `OpenPlugin`): viewed only unless
    /// `/e`; the file's name, its quotes taken off.
    pub fn parse(command: &str) -> (Self, String) {
        let mut options = Self {
            look_only: true,
            ..Self::default()
        };
        let mut rest = command.trim_start();
        while let Some(key) = rest.strip_prefix('/') {
            let mut chars = key.chars();
            match chars.next().map(|ch| ch.to_ascii_lowercase()) {
                Some('d') => options.dos = true,
                Some('e') => options.look_only = false,
                Some('n') => options.line_nums = true,
                Some('m') => options.full_memo = true,
                _ => {}
            }
            rest = chars.as_str().trim_start();
        }
        let name = rest.trim();
        let name = (name.strip_prefix('"').and_then(|n| n.strip_suffix('"'))).unwrap_or(name);
        (options, name.to_string())
    }
}

/// The rows above and below the records: the status line, the fields' names, the key bar.
pub const FRAME_ROWS: usize = 3;

/// The table on screen.
#[derive(Debug)]
pub struct Look {
    pub table: Table,
    /// The file's name on the status line.
    pub name: String,
    /// The fields shown, by their index in the table (system ones, `_NullFlags`, left out); a column's
    /// `field` is its place here.
    pub fields: Vec<usize>,
    pub columns: Columns,
    pub records: Records,
    pub coding: Coding,
    pub chars: Chars,
    pub options: Options,
    pub formats: Formats,
    pub width: usize,
    pub height: usize,
    /// The search's text, its case and whether in all fields (F7; the status line's `A!<...>`).
    /// The search kept between keys.
    pub find: Find,
    /// Enter's edit line.
    pub edit: Option<Edit>,
    /// F9's choices.
    pub export: Export,
    /// The formats values are edited and conditions typed in.
    pub input: Formats,
    /// The configuration the table opened with (Alt+F1 changes it).
    pub config: Config,
    /// The template written as the window closes.
    pub autosave: bool,
    /// The flags before the template's (Alt+F6 brings them back).
    pub entry: Flags,
}

impl Look {
    /// The table at `path` on a screen of `width` x `height`: for writing too unless viewed only, viewed
    /// only when it cannot be written (LookDBF's `ShowDBF`).
    pub fn open(
        path: &Path,
        mut options: Options,
        (width, height): (usize, usize),
    ) -> io::Result<Self> {
        let table = Table::open_as(path, !options.look_only)?;
        options.look_only |= !table.writable;
        let name = path.to_string_lossy().into_owned();
        Ok(Self::new(table, name, options, (width, height)))
    }

    /// The window on `table` (LookDBF's `InitColumns`).
    pub fn new(
        table: Table,
        name: String,
        options: Options,
        (width, height): (usize, usize),
    ) -> Self {
        let formats = Formats::default();
        let fields: Vec<usize> = (table.fields.iter().enumerate())
            .filter(|(_, field)| field.flags & 0x01 == 0)
            .map(|(at, _)| at)
            .collect();
        let count = table.count;
        let export = Export::new(&name, table.header.kind);
        let coding = Coding {
            dos: options.dos,
            table: None,
        };
        let mut look = Self {
            table,
            name,
            fields,
            columns: Columns::new(&[], 0),
            records: Records::new(count, height.saturating_sub(FRAME_ROWS)),
            coding,
            input: formats.clone(),
            config: Config::default(),
            autosave: false,
            entry: Flags {
                coding,
                line_nums: options.line_nums,
                autosave: false,
            },
            chars: chars_of(None),
            options,
            formats,
            width,
            height,
            find: Find::default(),
            edit: None,
            export,
        };
        look.columns = Columns::new(&look.column_specs(), look.room());
        look
    }

    pub(crate) fn column_specs(&self) -> Vec<(Vec<u8>, usize, bool)> {
        (self.fields.iter())
            .map(|&at| {
                let field = &self.table.fields[at];
                let width = value::width(field, &self.formats);
                (field.name.clone(), width, field.is_numeric())
            })
            .collect()
    }

    /// The field of column `column` (its place in `columns.shown`).
    pub fn field_of(&self, column: usize) -> Option<&Field> {
        let column = self.columns.shown.get(column)?;
        self.table.fields.get(*self.fields.get(column.field)?)
    }

    /// The current column's field.
    pub fn current_field(&self) -> Option<&Field> {
        self.field_of(self.columns.current)
    }

    /// The width of a record's number (LookDBF's `Wrec`: the count's digits and one).
    pub fn number_width(&self) -> usize {
        digits(u64::from(self.table.count)) + 1
    }

    /// The columns before the fields: the deletion flag (the record's number before it) and a separator.
    pub fn lead(&self) -> usize {
        if self.options.line_nums {
            self.number_width() + 2
        } else {
            2
        }
    }

    /// The screen's width for the fields.
    pub fn room(&self) -> usize {
        self.width.saturating_sub(self.lead()).max(2)
    }

    /// The rows for records.
    pub fn page(&self) -> usize {
        self.height.saturating_sub(FRAME_ROWS).max(1)
    }

    /// A new console size.
    pub fn resize(&mut self, width: usize, height: usize) {
        self.width = width;
        self.height = height;
        self.records.resize(self.page());
        self.columns.resize(self.room());
    }

    /// Record numbers shown or not (the configuration): the fields' room changes.
    pub fn set_line_nums(&mut self, on: bool) {
        self.options.line_nums = on;
        self.columns.resize(self.room());
    }

    /// The text of `bytes` of a text field in the coding shown.
    pub fn text(&self, bytes: &[u8]) -> String {
        bytes.iter().map(|&b| self.chars[usize::from(b)]).collect()
    }

    /// The record `number`'s bytes; none when it cannot be read.
    pub fn record(&mut self, number: u32) -> Option<Vec<u8>> {
        self.table.record(number).ok()
    }

    /// The current record's number.
    pub fn current_record(&self) -> Option<u32> {
        self.records.current()
    }

    /// The current field's value in the current record as shown (Ctrl+Ins copies it trimmed).
    pub fn current_value(&mut self) -> Option<String> {
        let number = self.current_record()?;
        let record = self.record(number)?;
        let field = self.current_field()?;
        let shown = value::shown(field, &record, self.table.null_flags, &self.formats, true);
        let text = if field.is_char() {
            self.text(&shown)
        } else {
            String::from_utf8_lossy(&shown).into_owned()
        };
        Some(text)
    }
}

/// The decimal digits of `n`.
pub fn digits(n: u64) -> usize {
    n.checked_ilog10().map_or(1, |log| log as usize + 1)
}

#[cfg(test)]
#[path = "look_tests.rs"]
mod tests;
