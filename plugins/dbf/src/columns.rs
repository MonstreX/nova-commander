//! The table's columns as LookDBF keeps them (`InitColumns`, `GoLeft`, `GoRight`, `GoFirst`,
//! `GoLast`, `Clmn*`): the shown ones in their order, the hidden ones (Shift+Del) most recent last,
//! each its width with its separator, its own name (Shift+Enter) and how far its value is scrolled
//! (Alt+Left / Alt+Right); the current column and the first one on screen.

/// A column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// The field's index in the table.
    pub field: usize,
    /// Its name as shown (the field's, or the user's; 25 characters at most).
    pub name: Vec<u8>,
    /// Its width with the separator after it.
    pub width: usize,
    /// The value's first character shown.
    pub pos: usize,
    /// The value's width (LookDBF's `FiWidth`).
    pub value_width: usize,
    /// A number (narrowing keeps its right end).
    pub numeric: bool,
}

/// The longest name a column takes (LookDBF's `Column::name`).
pub const NAME_MAX: usize = 25;

/// The columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Columns {
    pub shown: Vec<Column>,
    /// Hidden, the most recent last.
    pub hidden: Vec<Column>,
    pub current: usize,
    pub first: usize,
    /// The screen's width for columns (past the record's flag, its number).
    pub room: usize,
}

impl Columns {
    /// The columns of `fields` (`(name, value width, numeric)`), each as wide as its value or its name
    /// and its frame, at most `room` (LookDBF's `InitColumns`).
    pub fn new(fields: &[(Vec<u8>, usize, bool)], room: usize) -> Self {
        let shown = (fields.iter().enumerate())
            .map(|(field, (name, value_width, numeric))| {
                let width = (value_width + 1).max(name.len() + 2).min(room.max(2));
                Column {
                    field,
                    name: name.clone(),
                    width,
                    pos: 0,
                    value_width: *value_width,
                    numeric: *numeric,
                }
            })
            .collect();
        Self {
            shown,
            hidden: Vec::new(),
            current: 0,
            first: 0,
            room,
        }
    }

    /// The current column.
    pub fn current(&self) -> Option<&Column> {
        self.shown.get(self.current)
    }

    fn span(&self, from: usize, to: usize) -> usize {
        self.shown[from..=to].iter().map(|c| c.width).sum()
    }

    /// The first column on screen moved so the current one is whole on it.
    fn fit(&mut self) {
        if self.shown.is_empty() {
            return;
        }
        self.current = self.current.min(self.shown.len() - 1);
        self.first = self.first.min(self.current);
        while self.first < self.current && self.span(self.first, self.current) > self.room {
            self.first += 1;
        }
    }

    /// The screen of `room` columns (a new console size).
    pub fn resize(&mut self, room: usize) {
        self.room = room;
        self.fit();
    }

    /// Where the current column starts, from the first one's start.
    pub fn x(&self) -> usize {
        self.shown[self.first..self.current]
            .iter()
            .map(|c| c.width)
            .sum()
    }

    /// The columns on screen: each with where it starts (part of the last one may be past the edge).
    pub fn on_screen(&self) -> Vec<(usize, usize)> {
        let mut x = 0;
        let mut columns = Vec::new();
        for index in self.first..self.shown.len() {
            if x >= self.room {
                break;
            }
            columns.push((index, x));
            x += self.shown[index].width;
        }
        columns
    }

    /// One column left (Left); whether anything moved.
    pub fn left(&mut self) -> bool {
        if self.current == 0 {
            return false;
        }
        self.current -= 1;
        self.fit();
        true
    }

    /// One column right (Right).
    pub fn right(&mut self) -> bool {
        if self.current + 1 >= self.shown.len() {
            return false;
        }
        self.current += 1;
        self.fit();
        true
    }

    /// The first column (Home).
    pub fn home(&mut self) -> bool {
        let moved = self.current != 0 || self.first != 0;
        self.current = 0;
        self.first = 0;
        moved
    }

    /// The last column, as many before it on screen as there is room for (End).
    pub fn end(&mut self) -> bool {
        let Some(last) = self.shown.len().checked_sub(1) else {
            return false;
        };
        let mut first = last;
        while first > 0 && self.span(first - 1, last) <= self.room {
            first -= 1;
        }
        let moved = (self.current, self.first) != (last, first);
        self.current = last;
        self.first = first;
        moved
    }

    /// The current column hidden (Shift+Del); never the last one shown.
    pub fn hide(&mut self) -> bool {
        if self.shown.len() < 2 {
            return false;
        }
        let column = self.shown.remove(self.current);
        self.hidden.push(column);
        self.fit();
        true
    }

    /// The hidden column `which` (its place in `hidden`) shown again before the current one, which it
    /// becomes (Shift+Ins).
    pub fn show(&mut self, which: usize) -> bool {
        if which >= self.hidden.len() {
            return false;
        }
        let column = self.hidden.remove(which);
        let at = self.current.min(self.shown.len());
        self.shown.insert(at, column);
        self.current = at;
        self.fit();
        true
    }

    /// The column of field `field` made current, shown again when it was hidden (F2's choice).
    pub fn go_to_field(&mut self, field: usize) -> bool {
        if let Some(at) = self.shown.iter().position(|c| c.field == field) {
            if at == self.current {
                return false;
            }
            self.current = at;
            if at < self.first {
                self.first = at;
            }
            self.fit();
            return true;
        }
        match self.hidden.iter().position(|c| c.field == field) {
            Some(which) => self.show(which),
            None => false,
        }
    }

    /// The current column moved left (Ctrl+Left) or right (Ctrl+Right).
    pub fn shift(&mut self, right: bool) -> bool {
        if self.shown.len() < 2 {
            return false;
        }
        let to = if right {
            if self.current + 1 >= self.shown.len() {
                return false;
            }
            self.current + 1
        } else {
            if self.current == 0 {
                return false;
            }
            self.current - 1
        };
        self.shown.swap(self.current, to);
        self.current = to;
        self.fit();
        true
    }

    /// The current column one narrower (Shift+Left): a number shows its right end.
    pub fn narrow(&mut self) -> bool {
        let Some(column) = self.shown.get_mut(self.current) else {
            return false;
        };
        if column.width < 3 {
            return false;
        }
        column.width -= 1;
        if column.width <= column.value_width && column.numeric {
            column.pos += 1;
        }
        true
    }

    /// The current column one wider (Shift+Right), while it fits on screen.
    pub fn widen(&mut self) -> bool {
        let x = self.x();
        let room = self.room;
        let Some(column) = self.shown.get_mut(self.current) else {
            return false;
        };
        if column.width + 3 > room || x + column.width + 3 > room {
            return false;
        }
        column.width += 1;
        column.pos = column.pos.saturating_sub(1);
        true
    }

    /// The current column's value scrolled (Alt+Left, Alt+Right, Alt+Home, Alt+End).
    pub fn scroll(&mut self, how: Scroll) -> bool {
        let Some(column) = self.shown.get_mut(self.current) else {
            return false;
        };
        if column.width > column.value_width {
            return false;
        }
        let shown = column.width - 1;
        let last = column.value_width - shown;
        let pos = match how {
            Scroll::Home => 0,
            Scroll::Left => column.pos.saturating_sub(1),
            Scroll::Right if column.pos < last => column.pos + 1,
            Scroll::Right => column.pos,
            Scroll::End => last,
        };
        let moved = pos != column.pos;
        column.pos = pos;
        moved
    }

    /// The current column's name (Shift+Enter), 25 characters at most.
    pub fn rename(&mut self, name: Vec<u8>) {
        if let Some(column) = self.shown.get_mut(self.current) {
            column.name = name.into_iter().take(NAME_MAX).collect();
        }
    }

    /// The column at screen column `x` (from the first one's start): the last one past them all.
    pub fn at_x(&self, x: usize) -> Option<usize> {
        let screen = self.on_screen();
        (screen.iter())
            .find(|&&(index, start)| x < start + self.shown[index].width)
            .or(screen.last())
            .map(|&(index, _)| index)
    }

    /// The column `index` made current (a click).
    pub fn set_current(&mut self, index: usize) -> bool {
        if index >= self.shown.len() || index == self.current {
            return false;
        }
        self.current = index;
        self.fit();
        true
    }
}

/// How Alt and the arrows scroll a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scroll {
    Home,
    Left,
    Right,
    End,
}

#[cfg(test)]
#[path = "columns_tests.rs"]
mod tests;
