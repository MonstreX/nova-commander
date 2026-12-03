//! The records on screen as LookDBF moves over them (`GoUp`, `GoDn`, `GoTop`, `GoBot`, `GoNextMark`,
//! `GoPrevMark`, the marks' keys, F5): all records, or (F5) the marked ones only; the first record on
//! screen and the cursor's row; the marks, one bit a record.

/// The records shown, the marks and the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Records {
    count: u32,
    marks: Vec<bool>,
    marked: u32,
    /// F5: the marked records only (their numbers, in order).
    only: Option<Vec<u32>>,
    /// The first record on screen, by its place in what is shown.
    pub top: usize,
    /// The cursor's row on screen.
    pub row: usize,
    /// The rows the screen holds.
    pub page: usize,
}

impl Records {
    /// `count` records, none marked, the first at the top of a screen of `page` rows.
    pub fn new(count: u32, page: usize) -> Self {
        Self {
            count,
            marks: vec![false; count as usize + 1],
            marked: 0,
            only: None,
            top: 0,
            row: 0,
            page: page.max(1),
        }
    }

    /// The records shown.
    pub fn len(&self) -> usize {
        match &self.only {
            Some(only) => only.len(),
            None => self.count as usize,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The number of the record at place `at` of what is shown.
    pub fn at(&self, at: usize) -> Option<u32> {
        match &self.only {
            Some(only) => only.get(at).copied(),
            None => (at < self.count as usize).then(|| at as u32 + 1),
        }
    }

    /// The place of record `number` in what is shown.
    pub fn place(&self, number: u32) -> Option<usize> {
        match &self.only {
            Some(only) => only.binary_search(&number).ok(),
            None => (1..=self.count)
                .contains(&number)
                .then(|| number as usize - 1),
        }
    }

    /// The last row with a record (LookDBF's `botY`).
    pub fn bottom(&self) -> usize {
        self.len()
            .saturating_sub(self.top)
            .min(self.page)
            .saturating_sub(1)
    }

    /// The records on screen, top to bottom.
    pub fn shown(&self) -> Vec<u32> {
        (self.top..self.top + self.bottom() + 1)
            .filter_map(|at| self.at(at))
            .collect()
    }

    /// The record under the cursor.
    pub fn current(&self) -> Option<u32> {
        self.at(self.top + self.row)
    }

    /// The screen of `page` rows (a new console size), the cursor kept on screen.
    pub fn resize(&mut self, page: usize) {
        self.page = page.max(1);
        self.row = self.row.min(self.bottom());
    }

    /// Up `delta` rows (Up, PgUp, the wheel); whether anything moved.
    pub fn up(&mut self, delta: usize) -> bool {
        if self.row == 0 && self.top == 0 {
            return false;
        }
        if self.row >= delta {
            self.row -= delta;
            return true;
        }
        self.row = 0;
        self.top = self.top.saturating_sub(delta);
        true
    }

    /// Down `delta` rows (Down, PgDn, the wheel): the cursor to the bottom row first, then the page
    /// on, the last page full; whether anything moved.
    pub fn down(&mut self, delta: usize) -> bool {
        let bottom = self.bottom();
        let last_page = self.top + bottom + 1 >= self.len();
        if self.row == bottom && (last_page || bottom + 1 < self.page) {
            return false;
        }
        if self.row + delta <= bottom {
            self.row += delta;
            return true;
        }
        self.row = bottom;
        if bottom + 1 < self.page {
            return true;
        }
        let last_top = self.len().saturating_sub(self.page);
        self.top = (self.top + delta).min(last_top);
        true
    }

    /// The first record (Ctrl+PgUp).
    pub fn to_first(&mut self) -> bool {
        let moved = self.top != 0 || self.row != 0;
        self.top = 0;
        self.row = 0;
        moved
    }

    /// The last record (Ctrl+PgDn).
    pub fn to_last(&mut self) -> bool {
        let (top, row) = if self.len() <= self.page {
            (0, self.len().saturating_sub(1))
        } else {
            (self.len() - self.page, self.page - 1)
        };
        let moved = (top, row) != (self.top, self.row);
        self.top = top;
        self.row = row;
        moved
    }

    /// The cursor on record `number` (Alt+F8, a search's find): on its row when it is on screen,
    /// else at the top; F5's marked only left when it is not marked.
    pub fn go_to(&mut self, number: u32) -> bool {
        if self.only.is_some() && !self.is_marked(number) {
            self.only = None;
        }
        let Some(place) = self.place(number) else {
            return false;
        };
        if (self.top..=self.top + self.bottom()).contains(&place) {
            self.row = place - self.top;
        } else {
            self.top = place;
            self.row = 0;
        }
        true
    }

    pub fn is_marked(&self, number: u32) -> bool {
        self.marks.get(number as usize).copied().unwrap_or(false)
    }

    /// The marked records' count.
    pub fn marked(&self) -> u32 {
        self.marked
    }

    /// F5's marked records only.
    pub fn marked_only(&self) -> bool {
        self.only.is_some()
    }

    /// Record `number` marked or not.
    pub fn set_mark(&mut self, number: u32, on: bool) {
        let Some(mark) = self.marks.get_mut(number as usize).filter(|_| number > 0) else {
            return;
        };
        if *mark != on {
            *mark = on;
            if on {
                self.marked += 1;
            } else {
                self.marked -= 1;
            }
        }
    }

    /// Every record marked (Grey +), none (Grey -), each the other way (Grey *).
    pub fn mark_all(&mut self, how: MarkAll) {
        for number in 1..=self.count {
            let on = match how {
                MarkAll::Set => true,
                MarkAll::Clear => false,
                MarkAll::Invert => !self.is_marked(number),
            };
            self.set_mark(number, on);
        }
    }

    /// F5's view after the marks changed: the marked ones again, or all when none is marked (LookDBF's
    /// `ShowF5`), the cursor kept on its record where it can be.
    pub fn marks_changed(&mut self) {
        if self.only.is_none() {
            return;
        }
        let current = self.current();
        if self.marked == 0 {
            self.only = None;
        } else {
            self.only = Some(self.marked_numbers());
        }
        self.keep(current);
    }

    fn marked_numbers(&self) -> Vec<u32> {
        (1..=self.count).filter(|&n| self.is_marked(n)).collect()
    }

    /// The cursor back on `record` (or the nearest after it), on screen.
    fn keep(&mut self, record: Option<u32>) {
        let place = record.and_then(|record| {
            (0..self.len()).find(|&at| self.at(at).is_some_and(|n| n >= record))
        });
        let place = place.unwrap_or(self.len().saturating_sub(1));
        if place < self.top || place > self.top + self.page.saturating_sub(1) {
            self.top = place;
        }
        self.top = self.top.min(self.len().saturating_sub(1));
        self.row = place.saturating_sub(self.top).min(self.bottom());
    }

    /// F5: all records or the marked ones only (nothing without marks; LookDBF's `MarkFindFirst`: the
    /// first marked one on screen at the top, else the first marked one).
    pub fn toggle_marked_only(&mut self) -> bool {
        if self.marked == 0 {
            return false;
        }
        if self.only.is_some() {
            let current = self.current();
            self.only = None;
            self.top = current.map_or(0, |n| n as usize - 1);
            self.row = 0;
            self.top = self.top.min(self.len().saturating_sub(1));
            return true;
        }
        let first = self.shown().into_iter().find(|&n| self.is_marked(n));
        self.only = Some(self.marked_numbers());
        let first = first.or_else(|| self.at(0));
        self.top = first.and_then(|n| self.place(n)).unwrap_or(0);
        self.row = 0;
        true
    }

    /// The next marked record after the cursor (Ctrl+Down).
    pub fn next_marked(&mut self) -> bool {
        let Some(current) = self.current() else {
            return false;
        };
        match (current + 1..=self.count).find(|&n| self.is_marked(n)) {
            Some(number) => self.go_to(number),
            None => false,
        }
    }

    /// The marked record before the cursor (Ctrl+Up).
    pub fn previous_marked(&mut self) -> bool {
        let Some(current) = self.current() else {
            return false;
        };
        match (1..current).rev().find(|&n| self.is_marked(n)) {
            Some(number) => self.go_to(number),
            None => false,
        }
    }

    /// A record appended (F4's Append): one more to show and to mark.
    pub fn grow(&mut self, count: u32) {
        self.count = count;
        self.marks.resize(count as usize + 1, false);
        self.marks_changed();
    }
}

/// How Grey + - * mark every record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkAll {
    Set,
    Clear,
    Invert,
}

#[cfg(test)]
#[path = "records_tests.rs"]
mod tests;
