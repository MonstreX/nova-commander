//! The configuration applied to a table (LookDBF's `GetConfig`) and its template (`PutTemplate`,
//! `GetTemplate`, `DelTemplate`): the table's own coding, record numbers, autosave, masks, formats,
//! search, conditions and columns, kept beside it as `<name>.tmp` (lines of `key=value` of the program's
//! own, not LookDBF's binary records; texts in hex).

use std::fmt::Write;
use std::path::PathBuf;

use crate::columns::{Column, Columns};
use crate::config::Config;
use crate::dates::DateFormat;
use crate::find::{Condition, Conditions};
use crate::look::{Coding, Look};

/// What a template changes past the columns (LookDBF's `Flags`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flags {
    pub coding: Coding,
    pub line_nums: bool,
    pub autosave: bool,
}

/// The texts of a template's value: `bytes` in hex.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02X}");
        out
    })
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

fn unhex_text(text: &str) -> Option<String> {
    String::from_utf8(unhex(text)?).ok()
}

fn flag(on: bool) -> &'static str {
    if on { "1" } else { "0" }
}

fn column_text(column: &Column) -> String {
    let name = hex(&column.name);
    format!("{};{};{};{name}", column.field, column.width, column.pos)
}

fn condition_text(condition: &Condition) -> String {
    let text = hex(condition.text.as_bytes());
    format!("{};{};{text}", condition.field, condition.relation)
}

fn condition_of(parts: &[&str]) -> Option<Condition> {
    Some(Condition {
        field: parts.first()?.parse().ok()?,
        relation: parts.get(1)?.parse().ok()?,
        text: unhex_text(parts.get(2)?)?,
    })
}

/// The six formats' keys, shown, edited and exported.
const FORMATS: [&str; 6] = [
    "view.date",
    "view.time",
    "edit.date",
    "edit.time",
    "export.date",
    "export.time",
];

impl Look {
    /// The configuration applied: in a running window (Alt+F1) all of it, as a table opens the
    /// command line's `/d` and `/n` kept over it and the coding its header names over the default
    /// one; the columns as LookDBF's `InitColumns` makes them.
    pub fn apply(&mut self, config: &Config, in_run: bool) {
        let given = !in_run && self.options.dos;
        let named = (!in_run)
            .then(|| crate::look::dos_by_language(self.table.header.language))
            .flatten();
        self.coding = Coding {
            dos: given || named.unwrap_or(!config.win),
            table: (config.table != 0).then_some(config.table),
        };
        self.options.line_nums = config.line_nums || (!in_run && self.options.line_nums);
        self.autosave = config.autosave;
        self.formats = config.view.clone();
        self.input = config.input.clone();
        self.export.formats = config.export.clone();
        self.export.sep = config.separator.clone();
        self.find.sample.masks = config.masks;
        self.config = config.clone();
        self.reset_columns();
    }

    /// The columns as the table's fields give them (LookDBF's `InitColumns`).
    pub fn reset_columns(&mut self) {
        self.columns = Columns::new(&self.column_specs(), self.room());
    }

    /// What a template holds past the columns.
    pub fn flags(&self) -> Flags {
        Flags {
            coding: self.coding,
            line_nums: self.options.line_nums,
            autosave: self.autosave,
        }
    }

    /// Alt+F6: the template let go - the columns, the flags as the table opened, the configuration's
    /// formats and masks, the first record on top.
    pub fn release(&mut self) {
        let entry = self.entry;
        let config = self.config.clone();
        self.apply(&config, false);
        self.coding = entry.coding;
        self.options.line_nums = entry.line_nums;
        self.autosave = entry.autosave;
        self.reset_columns();
        self.records.top = 0;
        self.records.row = 0;
    }

    /// The template's file: the table's name with `.tmp` for its extension.
    pub fn template_path(&self) -> PathBuf {
        self.table.path.with_extension("tmp")
    }

    /// The template's text.
    pub fn template(&self) -> String {
        let mut lines = vec![
            SIGNATURE.to_string(),
            format!("fields={}", self.fields.len()),
        ];
        lines.extend(
            self.columns
                .shown
                .iter()
                .map(|c| format!("shown={}", column_text(c))),
        );
        lines.extend(
            self.columns
                .hidden
                .iter()
                .map(|c| format!("hidden={}", column_text(c))),
        );
        lines.push(format!("column={}", self.columns.current));
        lines.push(format!("first={}", self.columns.first));
        lines.push(format!("top={}", self.records.top));
        lines.push(format!("row={}", self.records.row));
        lines.push(format!("dos={}", flag(self.coding.dos)));
        lines.push(format!("table={}", self.coding.table.unwrap_or(0)));
        lines.push(format!("numbers={}", flag(self.options.line_nums)));
        lines.push(format!("autosave={}", flag(self.autosave)));
        let sample = &self.find.sample;
        let masks: String = sample.masks.iter().collect();
        lines.push(format!("masks={}", hex(masks.as_bytes())));
        let switches = [
            sample.case,
            sample.all,
            sample.invert,
            sample.words,
            self.find.confirm,
        ];
        let switches: String = switches.iter().map(|&on| flag(on)).collect();
        lines.push(format!("sample={switches};{}", hex(sample.text.as_bytes())));
        if let Some(conditions) = &self.find.conditions {
            let first = condition_text(&conditions.first);
            let second = condition_text(&conditions.second);
            lines.push(format!(
                "conditions={first};{};{second}",
                conditions.operator
            ));
        }
        let formats = [&self.formats, &self.input, &self.export.formats];
        let sources = formats
            .iter()
            .flat_map(|f| [f.date.source(), f.time.source()]);
        for (key, source) in FORMATS.iter().zip(sources) {
            lines.push(format!("{key}={}", hex(source.as_bytes())));
        }
        lines.push(String::new());
        lines.join("\n")
    }

    /// A template's text restored; false when it is not one of this table (LookDBF deletes it then
    /// and makes the columns anew).
    pub fn restore(&mut self, text: &str) -> bool {
        if text.lines().next() != Some(SIGNATURE) {
            return false;
        }
        let values: Vec<(&str, &str)> = text
            .lines()
            .filter_map(|line| line.split_once('='))
            .collect();
        let fields = values.iter().find(|(key, _)| *key == "fields");
        if fields.is_none_or(|(_, count)| count.parse() != Ok(self.fields.len())) {
            return false;
        }
        let restored = self.restore_columns(&values) && self.restore_values(&values);
        if !restored {
            self.reset_columns();
        }
        restored
    }

    fn restore_columns(&mut self, values: &[(&str, &str)]) -> bool {
        let specs = self.column_specs();
        let column = |text: &str| -> Option<Column> {
            let parts: Vec<&str> = text.split(';').collect();
            let field: usize = parts.first()?.parse().ok()?;
            let (_, value_width, numeric) = specs.get(field)?;
            Some(Column {
                field,
                width: parts.get(1)?.parse().ok().filter(|&w: &usize| w >= 2)?,
                pos: parts.get(2)?.parse().ok()?,
                name: unhex(parts.get(3)?)?,
                value_width: *value_width,
                numeric: *numeric,
            })
        };
        let list = |wanted: &str| -> Option<Vec<Column>> {
            (values.iter().filter(|(key, _)| *key == wanted))
                .map(|(_, text)| column(text))
                .collect()
        };
        let (Some(shown), Some(hidden)) = (list("shown"), list("hidden")) else {
            return false;
        };
        if shown.is_empty() {
            return true;
        }
        let number = |key: &str| self::number(values, key).unwrap_or(0);
        let current = number("column").min(shown.len() - 1);
        self.columns = Columns {
            first: number("first").min(current),
            current,
            shown,
            hidden,
            room: self.room(),
        };
        self.columns.resize(self.room());
        let len = self.records.len();
        self.records.top = number("top").min(len.saturating_sub(1));
        self.records.row = number("row");
        self.records.resize(self.page());
        true
    }

    fn restore_values(&mut self, values: &[(&str, &str)]) -> bool {
        let get = |key: &str| values.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
        let on = |key: &str, kept: bool| get(key).map_or(kept, |v| v == "1");
        self.coding.dos = on("dos", self.coding.dos);
        if let Some(table) = get("table").and_then(|t| t.parse::<u32>().ok()) {
            self.coding.table = (table != 0).then_some(table);
        }
        self.options.line_nums = on("numbers", self.options.line_nums);
        self.columns.resize(self.room());
        self.autosave = on("autosave", self.autosave);
        if let Some(masks) = get("masks").and_then(unhex_text) {
            self.find.sample.masks = crate::config::masks_of(&masks);
        }
        if let Some((switches, text)) = get("sample").and_then(|s| s.split_once(';')) {
            let Some(text) = unhex_text(text) else {
                return false;
            };
            let switch = |at: usize| switches.as_bytes().get(at) == Some(&b'1');
            let sample = &mut self.find.sample;
            (sample.case, sample.all, sample.invert, sample.words) =
                (switch(0), switch(1), switch(2), switch(3));
            sample.text = text;
            self.find.confirm = switch(4);
        }
        if let Some(conditions) = get("conditions") {
            let parts: Vec<&str> = conditions.split(';').collect();
            let first = condition_of(&parts);
            let second = parts.get(4..).and_then(condition_of);
            let operator = parts.get(3).and_then(|op| op.parse().ok());
            let (Some(first), Some(operator), Some(second)) = (first, operator, second) else {
                return false;
            };
            self.find.conditions = Some(Conditions {
                first,
                operator,
                second,
            });
        }
        let format = |key: &str| get(key).and_then(unhex_text).map(|f| DateFormat::parse(&f));
        let formats = [
            &mut self.formats.date,
            &mut self.formats.time,
            &mut self.input.date,
            &mut self.input.time,
            &mut self.export.formats.date,
            &mut self.export.formats.time,
        ];
        for (key, kept) in FORMATS.iter().zip(formats) {
            if let Some(format) = format(key) {
                *kept = format;
            }
        }
        true
    }

    /// The template written beside the table; another program's file of that name is left alone
    /// (review I1).
    pub fn save_template(&self) -> std::io::Result<()> {
        let path = self.template_path();
        if path.exists() && !is_ours(&path) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "not a template",
            ));
        }
        std::fs::write(path, self.template())
    }

    /// Ctrl+F6: the template's file deleted, when it is ours.
    pub fn delete_template(&self) {
        let path = self.template_path();
        if is_ours(&path) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// The table's template, when it has one, restored; one of ours not of this table deleted, a file
    /// of another program never (review I1).
    pub fn load_template(&mut self) {
        let path = self.template_path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        if !self.restore(&text) && text.starts_with(SIGNATURE) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// The first line of a template of ours: what tells it from another program's `.tmp`.
pub const SIGNATURE: &str = "nova-dbf-template 1";

/// Whether the file at `path` is a template of ours.
fn is_ours(path: &std::path::Path) -> bool {
    std::fs::read(path).is_ok_and(|bytes| bytes.starts_with(SIGNATURE.as_bytes()))
}

fn number(values: &[(&str, &str)], key: &str) -> Option<usize> {
    let (_, value) = values.iter().find(|(k, _)| *k == key)?;
    value.parse().ok()
}

#[cfg(test)]
#[path = "template_tests.rs"]
mod tests;
