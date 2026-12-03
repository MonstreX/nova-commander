//! LookDBF's search over the table (`FindNext`, `CondNext`, `GoFind`, `FindMark`, `Replace`,
//! `ReplaceAll`): the next record (and field) found from the cursor, the found records marked or
//! unmarked, the matches replaced; the status line's label of the search.

use crate::find::{Conditions, OPERATORS, RELATIONS, Sample};
use crate::keys::Problem;
use crate::look::Look;
use crate::table::Field;
use crate::{set, value};

/// The search kept between keys: F7's sample, or Alt+F7's conditions while they are the search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Find {
    pub sample: Sample,
    pub conditions: Option<Conditions>,
    /// Ctrl+F7 asks before each replace.
    pub confirm: bool,
}

impl Default for Find {
    fn default() -> Self {
        Self {
            sample: Sample::default(),
            conditions: None,
            confirm: true,
        }
    }
}

/// The records a search or a replace goes through (Ctrl+F7's "In marked only", "In unmarked only",
/// "In whole file").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Unmarked,
    Marked,
    All,
}

/// A place in the table: a record, a shown column, a character of the field's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub record: u32,
    pub column: usize,
    pub place: usize,
}

/// Turns a field's new text into the table's bytes (the program encodes a text field's).
pub type Encode<'e> = &'e dyn Fn(&Field, &str) -> Vec<u8>;

impl Look {
    /// A field's text as searched (a text field's decoded, a date in the format shown).
    pub fn edit_text(&self, field: &Field, record: &[u8]) -> String {
        self.text_in(field, record, &self.formats)
    }

    /// A field's text as edited (a date in the editing format).
    pub fn input_text(&self, field: &Field, record: &[u8]) -> String {
        self.text_in(field, record, &self.input)
    }

    fn text_in(&self, field: &Field, record: &[u8], formats: &crate::value::Formats) -> String {
        let bytes = value::for_edit(field, record, self.table.null_flags, formats);
        if field.is_char() {
            self.text(&bytes)
        } else {
            String::from_utf8_lossy(&bytes).into_owned()
        }
    }

    /// The search as the status line shows it: Alt+F7's conditions in brackets, else F7's sample with
    /// `a` case-sensitive (`A` not) and `‼` in all fields (`!` in the current one).
    pub fn search_label(&self) -> String {
        let Some(conditions) = &self.find.conditions else {
            let sample = &self.find.sample;
            let case = if sample.case { 'a' } else { 'A' };
            let all = if sample.all { '‼' } else { '!' };
            return format!("{case}{all}<{}>", sample.text);
        };
        let one = |condition: &crate::find::Condition| {
            let name = (self.table.fields.get(condition.field))
                .map_or_else(String::new, |field| self.text(&field.name));
            format!(
                "({name} {} {})",
                RELATIONS[condition.relation], condition.text
            )
        };
        let mut label = one(&conditions.first);
        if conditions.operator > 0 {
            label.push_str(&format!(
                " {} {}",
                OPERATORS[conditions.operator],
                one(&conditions.second)
            ));
        }
        label
    }

    /// Something to search for: a sample or conditions.
    pub fn has_search(&self) -> bool {
        self.find.conditions.is_some() || !self.find.sample.text.is_empty()
    }

    fn in_scope(&self, number: u32, scope: Scope) -> bool {
        let marked = self.records.is_marked(number);
        if self.records.marked_only() {
            return marked && scope != Scope::Unmarked;
        }
        match scope {
            Scope::Unmarked => !marked,
            Scope::Marked => marked,
            Scope::All => true,
        }
    }

    /// Alt+F7's conditions on `record`.
    fn conditions_hold(&self, conditions: &Conditions, record: &[u8]) -> bool {
        let masks = self.find.sample.masks;
        let one = |condition: &crate::find::Condition| {
            (self.table.fields.get(condition.field)).is_some_and(|field| {
                condition.holds(field, record, &self.input, |b| self.text(b), masks)
            })
        };
        let first = one(&conditions.first);
        match conditions.operator {
            0 => first,
            1 => first && one(&conditions.second),
            2 => first || one(&conditions.second),
            3 => first ^ one(&conditions.second),
            _ => !(first ^ one(&conditions.second)),
        }
    }

    /// Column `column`'s text in `record`.
    fn column_text(&self, column: usize, record: &[u8]) -> Option<Vec<char>> {
        let field = self.field_of(column)?;
        Some(self.edit_text(field, record).chars().collect())
    }

    /// The sample's first match from `at` on in the records of `scope`: in all the shown fields or
    /// `at`'s column only; an inverted sample's a field without it (its length 0).
    pub fn match_from(&mut self, at: Spot, scope: Scope) -> Option<(Spot, usize)> {
        let all = self.find.sample.all;
        let columns = self.columns.shown.len();
        let mut spot = at;
        while spot.record <= self.table.count {
            if self.in_scope(spot.record, scope) {
                let record = self.record(spot.record)?;
                let range = if all {
                    spot.column..columns
                } else {
                    spot.column..spot.column + 1
                };
                for column in range {
                    let place = if column == spot.column { spot.place } else { 0 };
                    let Some(text) = self.column_text(column, &record) else {
                        continue;
                    };
                    let sample = &self.find.sample;
                    let found = Spot {
                        column,
                        place: 0,
                        ..spot
                    };
                    if sample.invert {
                        if place == 0 && sample.find(&text, 0).is_none() {
                            return Some((found, 0));
                        }
                    } else if let Some((place, len)) = sample.find(&text, place) {
                        return Some((Spot { place, ..found }, len));
                    }
                }
            }
            spot = Spot {
                record: spot.record + 1,
                column: if all { 0 } else { at.column },
                place: 0,
            };
        }
        None
    }

    /// The next record holding the conditions after `after`.
    fn conditions_next(&mut self, after: u32) -> Option<u32> {
        let conditions = self.find.conditions.clone()?;
        for number in after + 1..=self.table.count {
            if self.records.marked_only() && !self.records.is_marked(number) {
                continue;
            }
            let record = self.record(number)?;
            if self.conditions_hold(&conditions, &record) {
                return Some(number);
            }
        }
        None
    }

    /// The cursor on a find: its record, and its column for a search in all fields.
    pub fn go_found(&mut self, spot: Spot) {
        self.records.go_to(spot.record);
        if self.find.sample.all && self.find.conditions.is_none() {
            self.columns.set_current(spot.column);
        }
    }

    /// Shift+F7, F3, F7's "Find first": the next find after the cursor (the next field of its record
    /// first in all fields); false when there is none.
    pub fn find_next(&mut self) -> bool {
        let Some(current) = self.current_record() else {
            return false;
        };
        let column = self.columns.current;
        let found = if self.find.conditions.is_some() {
            self.conditions_next(current).map(|record| Spot {
                record,
                column,
                place: 0,
            })
        } else {
            let start = if self.find.sample.all {
                Spot {
                    record: current,
                    column: column + 1,
                    place: 0,
                }
            } else {
                Spot {
                    record: current + 1,
                    column,
                    place: 0,
                }
            };
            self.match_from(start, Scope::All).map(|(spot, _)| spot)
        };
        found.map(|spot| self.go_found(spot)).is_some()
    }

    /// F7's / Alt+F7's "Select found recs" (`on`) or "Unselect found recs" from the cursor's record
    /// down: how many were found (LookDBF's `FindMark`).
    pub fn mark_found(&mut self, on: bool) -> u32 {
        let Some(current) = self.current_record() else {
            return 0;
        };
        let conditions = self.find.conditions.clone();
        let mut count = 0;
        for number in current..=self.table.count {
            if !on && self.records.marked_only() && !self.records.is_marked(number) {
                continue;
            }
            let Some(record) = self.record(number) else {
                break;
            };
            let found = match &conditions {
                Some(conditions) => self.conditions_hold(conditions, &record),
                None => self.record_matches(&record),
            };
            if found {
                self.records.set_mark(number, on);
                count += 1;
            }
        }
        self.records.marks_changed();
        count
    }

    /// The sample matched in the current field or, in all fields, in any shown one.
    fn record_matches(&self, record: &[u8]) -> bool {
        let sample = &self.find.sample;
        let current = self.columns.current;
        let mut columns: Vec<usize> = vec![current];
        if sample.all {
            columns.extend((0..self.columns.shown.len()).filter(|&c| c != current));
        }
        (columns.into_iter())
            .filter_map(|column| self.column_text(column, record))
            .any(|text| sample.matches(&text))
    }

    /// The field's text at `spot` with its match (`len` long) replaced by `with`, and where the search
    /// goes on.
    pub fn replaced(&mut self, spot: Spot, len: usize, with: &str) -> Option<(String, usize)> {
        let record = self.record(spot.record)?;
        let text = self.column_text(spot.column, &record)?;
        let (text, next) = self.find.sample.replace(&text, (spot.place, len), with);
        Some((text.into_iter().collect(), next))
    }

    /// The match at `spot` replaced and written: where the search goes on.
    pub fn replace_at(
        &mut self,
        spot: Spot,
        len: usize,
        with: &str,
        encode: Encode<'_>,
    ) -> Result<usize, Problem> {
        let field = self.field_of(spot.column).cloned().ok_or(Problem::Read)?;
        let (text, next) = self.replaced(spot, len, with).ok_or(Problem::Read)?;
        let mut record = self.record(spot.record).ok_or(Problem::Read)?;
        let bytes = encode(&field, &text);
        let flags = self.table.null_flags;
        set::set_field(&field, &mut record, flags, &self.formats, &bytes);
        (self.table.write_record(spot.record, &record)).map_err(|_| Problem::Write)?;
        Ok(next.max(spot.place + usize::from(len == 0 && next == spot.place)))
    }

    /// Every match from `from` on in `scope` replaced: how many.
    pub fn replace_all(
        &mut self,
        from: Spot,
        scope: Scope,
        with: &str,
        encode: Encode<'_>,
    ) -> Result<u32, Problem> {
        let mut spot = from;
        let mut count = 0;
        while let Some((found, len)) = self.match_from(spot, scope) {
            let next = self.replace_at(found, len, with, encode)?;
            count += 1;
            spot = Spot {
                place: next,
                ..found
            };
        }
        Ok(count)
    }
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
