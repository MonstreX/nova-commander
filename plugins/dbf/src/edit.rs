//! LookDBF's editing keys in the table's window (`EditField`, `ActualRecord`, `ActualSelected`, the
//! `DN_KEY` cases): Enter's edit line over the cell, Del's deletion flag, Ctrl+Del's null, Ctrl+D /
//! Ctrl+I on the marked records; a table viewed only says so.

use crate::keys::{Act, Ask, Problem};
use crate::line::{EditLine, LineKey};
use crate::look::Look;
use crate::table::DELETED;
use crate::{set, value};

/// Enter's edit: the line, the record and the column it edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub line: EditLine,
    pub record: u32,
    pub column: usize,
}

/// A sample date shown in a format: its digits mark where a mask takes digits.
pub(crate) fn sample(format: &crate::dates::DateFormat) -> String {
    let stamp = crate::dates::Stamp {
        year: 2000,
        month: 1,
        day: 1,
        hour: 1,
        minute: 1,
        second: 1,
        milli: 1,
    };
    format.show(&stamp)
}

impl Look {
    /// A key while Enter's line is up: the line's; Enter writes the value (the program encodes it).
    pub fn edit_key(&mut self, name: &str, ch: Option<char>) -> Option<Act> {
        let edit = self.edit.as_mut()?;
        Some(match edit.line.key(name, ch) {
            LineKey::Changed => Act::Draw,
            LineKey::Nothing => Act::Nothing,
            LineKey::Cancel => {
                self.edit = None;
                Act::Draw
            }
            LineKey::Accept => Act::Ask(Ask::Store),
        })
    }

    /// Enter: the edit line over the current cell (none on a memo, a picture, `_NullFlags`; nothing
    /// in a table viewed only, as LookDBF's).
    pub fn start_edit(&mut self) -> Act {
        if self.options.look_only {
            return Act::Nothing;
        }
        let (Some(number), Some(field)) = (self.current_record(), self.current_field()) else {
            return Act::Nothing;
        };
        if matches!(field.kind, b'G' | b'P' | b'M' | b'0') {
            return Act::Nothing;
        }
        let field = field.clone();
        let Some(record) = self.record(number) else {
            return Act::Ask(Ask::Problem(Problem::Read));
        };
        let text = self.input_text(&field, &record);
        let mask = match field.kind {
            b'D' => Some(sample(&self.input.date)),
            b'T' => Some(sample(&self.input.time)),
            _ => None,
        };
        let max = value::width(&field, &self.input);
        self.edit = Some(Edit {
            line: EditLine::new(&text, max, mask.as_deref()),
            record: number,
            column: self.columns.current,
        });
        Act::Draw
    }

    /// Enter's value (the table's bytes) written into its field; the line gone.
    pub fn store(&mut self, bytes: &[u8]) -> Act {
        let Some(edit) = self.edit.take() else {
            return Act::Nothing;
        };
        let Some(field) = self.field_of(edit.column).cloned() else {
            return Act::Draw;
        };
        let flags = self.table.null_flags;
        let formats = self.input.clone();
        self.change(edit.record, |record| {
            set::set_field(&field, record, flags, &formats, bytes);
        })
    }

    /// Record `number` changed by `how` and written back.
    fn change(&mut self, number: u32, how: impl FnOnce(&mut Vec<u8>)) -> Act {
        let Some(mut record) = self.record(number) else {
            return Act::Ask(Ask::Problem(Problem::Read));
        };
        how(&mut record);
        match self.table.write_record(number, &record) {
            Ok(()) => Act::Draw,
            Err(_) => Act::Ask(Ask::Problem(Problem::Write)),
        }
    }

    /// Del: the current record's deletion flag the other way.
    pub fn toggle_deleted(&mut self) -> Act {
        if self.options.look_only {
            return Act::Ask(Ask::Problem(Problem::LookOnly));
        }
        let Some(number) = self.current_record() else {
            return Act::Nothing;
        };
        self.change(number, |record| {
            record[0] = if record[0] == DELETED { b' ' } else { DELETED };
        })
    }

    /// Ctrl+Del: the current field null (a nullable one only).
    pub fn set_null(&mut self) -> Act {
        if self.options.look_only {
            return Act::Nothing;
        }
        let (Some(number), Some(field)) = (self.current_record(), self.current_field().cloned())
        else {
            return Act::Nothing;
        };
        if field.null.is_none() || self.table.null_flags.is_none() {
            return Act::Nothing;
        }
        let flags = self.table.null_flags;
        self.change(number, |record| {
            set::set_null(&field, record, flags);
        })
    }

    /// Ctrl+D (`*`) / Ctrl+I (` `): the marked records' deletion flag.
    pub fn flag_marked(&mut self, flag: u8) -> Act {
        if self.options.look_only {
            return Act::Ask(Ask::Problem(Problem::LookOnly));
        }
        if self.records.marked() == 0 {
            return Act::Ask(Ask::Problem(Problem::NoMarks));
        }
        for number in 1..=self.table.count {
            if !self.records.is_marked(number) {
                continue;
            }
            let Some(record) = self.record(number) else {
                return Act::Ask(Ask::Problem(Problem::Read));
            };
            if record[0] == flag {
                continue;
            }
            if let Act::Ask(problem) = self.change(number, |record| record[0] = flag) {
                return Act::Ask(problem);
            }
        }
        Act::Draw
    }

    /// The edit line's place and text on screen: its column, row, the text shown, the cursor's column.
    pub fn edit_shown(&mut self) -> Option<(usize, usize, String, usize)> {
        let edit = self.edit.as_ref()?;
        let row = self
            .records
            .place(edit.record)?
            .checked_sub(self.records.top)?;
        let width = self.columns.shown.get(edit.column)?.width.saturating_sub(1);
        let x = self.lead() + self.columns.x();
        let edit = self.edit.as_mut()?;
        let (text, cursor) = edit.line.shown(width);
        Some((x, row + 2, text, x + cursor))
    }
}

#[cfg(test)]
#[path = "edit_tests.rs"]
mod tests;
