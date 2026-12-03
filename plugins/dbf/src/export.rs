//! LookDBF's export (`Export`, `ExpRec0/1/2`, `FieldValue`, `FieldCompare`, `ExpTxt`, `ExpHtm`): the
//! records to write (the marked ones, else all; the deleted left out when "Actual records only"),
//! sorted by up to three fields, written as text (columns padded or trimmed, a separator between
//! them) or as an HTML table; the DBF form in [`crate::out`]. The texts go out through `encode`, which
//! gives them the coding chosen.

use std::cmp::Ordering;
use std::io::{self, Write};

use crate::look::Look;
use crate::numbers;
use crate::table::{DELETED, Field};
use crate::value::{self, Formats};

/// The file's form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Text,
    Html,
    Dbf,
}

impl Form {
    pub const ALL: [Form; 3] = [Form::Text, Form::Html, Form::Dbf];

    pub fn extension(self) -> &'static str {
        match self {
            Form::Text => "txt",
            Form::Html => "htm",
            Form::Dbf => "dbf",
        }
    }
}

/// The export dialog's choices, kept between exports of a window.
#[derive(Debug, Clone, PartialEq)]
pub struct Export {
    /// The file's path without its extension.
    pub file: String,
    pub form: Form,
    /// 0 the table's own coding, 1 DOS, 2 Windows.
    pub coding: usize,
    /// The fields' names first.
    pub heads: bool,
    /// The deleted records left out.
    pub actual: bool,
    /// Text columns padded to their widths (else trimmed).
    pub spaces: bool,
    /// A separator between text columns.
    pub separator: bool,
    /// The separator: a character, or two hex digits of a byte.
    pub sep: String,
    /// A DBF's own kind byte (else the table's).
    pub file_type: bool,
    /// The kind byte in hex.
    pub kind: String,
    /// The dates' and stamps' formats in a text or an HTML file.
    pub formats: Formats,
    /// Up to three sort keys: a field's index in the table, descending.
    pub sort: Vec<(usize, bool)>,
    /// Only the head (no records).
    pub empty: bool,
}

impl Export {
    /// The first choices for a table at `path` of `kind` (LookDBF's `ShowDBF`).
    pub fn new(path: &str, kind: u8) -> Self {
        let file = match path.rfind(['.', '\\', '/']) {
            Some(at) if path[at..].starts_with('.') => path[..at].to_string(),
            _ => path.to_string(),
        };
        Self {
            file,
            form: Form::Text,
            coding: 0,
            heads: true,
            actual: true,
            spaces: true,
            separator: true,
            sep: "│".to_string(),
            file_type: false,
            kind: format!("{kind:02X}"),
            formats: Formats::default(),
            sort: Vec::new(),
            empty: false,
        }
    }

    /// The file written.
    pub fn path(&self) -> String {
        format!("{}.{}", self.file, self.form.extension())
    }
}

/// A sort key's value (LookDBF's `CondValue` by the field's kind).
#[derive(Debug, Clone, PartialEq)]
enum Key {
    Int(i64),
    Real(f64),
    Pair(u32, u32),
    Bytes(Vec<u8>),
}

impl Key {
    fn of(field: &Field, record: &[u8]) -> Self {
        let bytes = value::bytes(field, record);
        let word = |at: usize| {
            let mut four = [0u8; 4];
            four.copy_from_slice(&bytes[at..at + 4]);
            four
        };
        match field.kind {
            b'T' if bytes.len() == 8 => {
                Key::Pair(u32::from_le_bytes(word(0)), u32::from_le_bytes(word(4)))
            }
            b'I' if bytes.len() >= 4 => Key::Int(i64::from(i32::from_le_bytes(word(0)))),
            b'B' if bytes.len() >= 8 => Key::Real(numbers::field_double(bytes)),
            b'Y' if bytes.len() >= 8 => {
                let mut eight = [0u8; 8];
                eight.copy_from_slice(&bytes[..8]);
                Key::Int(i64::from_le_bytes(eight))
            }
            b'N' | b'F' => Key::Int(numbers::field_scaled(bytes, field.decimals)),
            _ => Key::Bytes(bytes.to_vec()),
        }
    }

    fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Key::Int(a), Key::Int(b)) => a.cmp(b),
            (Key::Real(a), Key::Real(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
            (Key::Pair(a, b), Key::Pair(c, d)) => (a, b).cmp(&(c, d)),
            (Key::Bytes(a), Key::Bytes(b)) => a.cmp(b),
            _ => Ordering::Equal,
        }
    }
}

/// Tells how far the work is and whether it is to stop: `(done, total) -> cancelled`.
pub type Tick<'t> = &'t dyn Fn(u64, u64) -> bool;

impl Look {
    /// The records to export in their order: the marked ones (else all), the deleted out when
    /// "Actual records only", sorted by the keys (equal ones in their order).
    pub fn export_records(&mut self, export: &Export, tick: Tick<'_>) -> io::Result<Vec<u32>> {
        let marked = self.records.marked() > 0;
        let total = u64::from(self.table.count);
        let mut chosen: Vec<(u32, Vec<Key>)> = Vec::new();
        for number in 1..=self.table.count {
            if tick(u64::from(number), total) {
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            if marked && !self.records.is_marked(number) {
                continue;
            }
            let record = self.table.record(number)?;
            if export.actual && record.first() == Some(&DELETED) {
                continue;
            }
            let keys = (export.sort.iter())
                .filter_map(|&(field, _)| self.table.fields.get(field))
                .map(|field| Key::of(field, &record))
                .collect();
            chosen.push((number, keys));
        }
        if !export.sort.is_empty() {
            chosen.sort_by(|(_, a), (_, b)| {
                (a.iter().zip(b).zip(&export.sort))
                    .map(|((a, b), &(_, descending))| {
                        let order = a.compare(b);
                        if descending { order.reverse() } else { order }
                    })
                    .find(|order| order.is_ne())
                    .unwrap_or(Ordering::Equal)
            });
        }
        Ok(chosen.into_iter().map(|(number, _)| number).collect())
    }

    /// The shown columns' fields and widths in a text file (a date's or a stamp's at least its
    /// format's).
    fn export_columns(&self, formats: &Formats) -> Vec<(Field, String, usize)> {
        (0..self.columns.shown.len())
            .filter_map(|column| {
                let field = self.field_of(column)?.clone();
                let shown = &self.columns.shown[column];
                let width = shown.width.saturating_sub(1);
                let width = match field.kind {
                    b'D' => width.max(formats.date.width()),
                    b'T' => width.max(formats.time.width()),
                    _ => width,
                };
                Some((field, self.text(&shown.name), width))
            })
            .collect()
    }

    /// A value as the export writes it (the export's date formats), decoded.
    fn export_value(&self, field: &Field, record: &[u8], formats: &Formats) -> String {
        let bytes = value::shown(field, record, self.table.null_flags, formats, true);
        if field.is_char() {
            self.text(&bytes)
        } else {
            String::from_utf8_lossy(&bytes).into_owned()
        }
    }

    /// The text file: the names' line, then a line a record; columns padded (numbers to the right,
    /// cut from the left) or trimmed, `sep` between them (LookDBF's `ExpTxt`).
    pub fn write_text(
        &mut self,
        out: &mut dyn Write,
        export: &Export,
        records: &[u32],
        sep: &[u8],
        encode: &dyn Fn(&str) -> Vec<u8>,
    ) -> io::Result<()> {
        let columns = self.export_columns(&export.formats);
        let line = |cells: Vec<String>, out: &mut dyn Write| -> io::Result<()> {
            let last = cells.len().saturating_sub(1);
            for (at, cell) in cells.iter().enumerate() {
                out.write_all(&encode(cell))?;
                if at < last {
                    out.write_all(sep)?;
                }
            }
            out.write_all(b"\r\n")
        };
        if export.heads {
            let cells = (columns.iter())
                .map(|(_, name, width)| {
                    if export.spaces {
                        pad_left_aligned(name, *width)
                    } else {
                        name.trim().to_string()
                    }
                })
                .collect();
            line(cells, out)?;
        }
        if export.empty {
            return Ok(());
        }
        for &number in records {
            let record = self.table.record(number)?;
            let cells = (columns.iter())
                .map(|(field, _, width)| {
                    let value = self.export_value(field, &record, &export.formats);
                    if !export.spaces {
                        value.trim().to_string()
                    } else if field.is_numeric() {
                        pad_right_aligned(&value, *width)
                    } else {
                        let width = if matches!(field.kind, b'D' | b'T') {
                            (*width).max(value.chars().count())
                        } else {
                            *width
                        };
                        pad_left_aligned(&value, width)
                    }
                })
                .collect();
            line(cells, out)?;
        }
        Ok(())
    }

    /// The HTML table: a row of the names, then a row a record, an empty cell as `&nbsp;` (LookDBF's
    /// `ExpHtm`; the text's `&`, `<` and `>` escaped).
    pub fn write_html(
        &mut self,
        out: &mut dyn Write,
        export: &Export,
        records: &[u32],
        encode: &dyn Fn(&str) -> Vec<u8>,
    ) -> io::Result<()> {
        let columns = self.export_columns(&export.formats);
        let row = |cells: Vec<String>, out: &mut dyn Write| -> io::Result<()> {
            out.write_all(b"<tr>")?;
            for cell in cells {
                let cell = cell.trim();
                out.write_all(b"<td>")?;
                if cell.is_empty() {
                    out.write_all(b"&nbsp;")?;
                } else {
                    out.write_all(&encode(&escape(cell)))?;
                }
                out.write_all(b"</td>")?;
            }
            out.write_all(b"</tr>\r\n")
        };
        out.write_all(b"<table border=\"2\">\r\n")?;
        if export.heads {
            row(
                columns.iter().map(|(_, name, _)| name.clone()).collect(),
                out,
            )?;
        }
        if !export.empty {
            for &number in records {
                let record = self.table.record(number)?;
                let cells = (columns.iter())
                    .map(|(field, _, _)| self.export_value(field, &record, &export.formats))
                    .collect();
                row(cells, out)?;
            }
        }
        out.write_all(b"</table>\r\n")
    }
}

/// `text` cut or padded to `width`, on the left.
pub fn pad_left_aligned(text: &str, width: usize) -> String {
    let mut cell: String = text.chars().take(width).collect();
    let len = cell.chars().count();
    cell.extend(std::iter::repeat_n(' ', width - len));
    cell
}

/// `text` padded on the left to `width`, its start cut when longer.
pub fn pad_right_aligned(text: &str, width: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let start = chars.len().saturating_sub(width);
    format!("{:>width$}", chars[start..].iter().collect::<String>())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The separator's bytes: two hex digits give a byte, one character itself (`│` becomes `¦` in a
/// Windows coding, as LookDBF's); none when it is off or empty.
pub fn separator(export: &Export, windows: bool, encode: &dyn Fn(&str) -> Vec<u8>) -> Vec<u8> {
    if !export.separator {
        return Vec::new();
    }
    let sep: Vec<char> = export.sep.chars().collect();
    match sep.as_slice() {
        [] => Vec::new(),
        [first, second, ..] if first.is_ascii_hexdigit() && second.is_ascii_hexdigit() => {
            let text: String = [*first, *second].iter().collect();
            u8::from_str_radix(&text, 16).map_or_else(|_| encode(&text), |byte| vec![byte])
        }
        [first, ..] => {
            let ch = if *first == '│' && windows {
                '¦'
            } else {
                *first
            };
            encode(&ch.to_string())
        }
    }
}

#[cfg(test)]
#[path = "export_tests.rs"]
mod tests;
