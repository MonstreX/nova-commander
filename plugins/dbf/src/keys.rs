//! LookDBF's keys and mouse in the table's window (its `DN_KEY`, `GoMouse`, `TopMouse`): moving over the
//! records and the columns, the marks, the columns' order, widths and names; what needs the program (a
//! dialog, a menu, the clipboard, the viewer) handed back as an [`Ask`].

use nc_plugin_sdk::{MouseAction, MouseEvent};

use crate::columns::Scroll;
use crate::look::{FRAME_ROWS, Look};
use crate::records::MarkAll;

/// What a key did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Nothing changed.
    Nothing,
    Draw,
    Close,
    /// Something the program's dialogs, menus or viewer do.
    Ask(Ask),
}

/// What the window asks the program for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// F2: the table's structure.
    Info,
    /// F6: the marked records' sums.
    Sum,
    /// F3, F4 on a memo field: the memo in the viewer or the editor.
    Memo { edit: bool },
    /// Ctrl+Ins: the field's value to the clipboard.
    Copy,
    /// Alt+F8: a record by its number.
    GoTo,
    /// Shift+Enter: the column's new name.
    Rename,
    /// Shift+Ins with more than one column hidden: which one.
    ShowColumn,
    /// F8: the other coding.
    Coding,
    /// Enter's line accepted: its text encoded and written.
    Store,
    /// F4 off a memo: the record's dialog (edit or append).
    Record,
    /// Shift+F2: the header's dialog.
    Header,
    /// Ctrl+F2: the pack, asked first.
    Pack,
    /// F7 / Ctrl+F: the sample's dialog.
    Search,
    /// Alt+F7: the conditions' dialog.
    Conditions,
    /// Shift+F7, F3 off a memo: the next find.
    Next,
    /// Ctrl+F7: the replace's dialog.
    Replace,
    /// F9: the export's dialog.
    Export,
    /// Shift+F9: the import's file name.
    Import,
    /// F1: the plugin's help.
    Help,
    /// Alt+F1: the configuration's dialog.
    Configure,
    /// Shift+F8: the second code page.
    Table,
    /// Shift+F6: the template saved, told.
    SaveTemplate,
    /// Alt+F6 the template let go, Ctrl+F6 deleted too.
    Release { delete: bool },
    /// Shift+F10: the template saved and the window closed.
    SaveAndClose,
    /// A message: what went wrong.
    Problem(Problem),
    /// Any other key for what the later steps add (search, export...).
    Key,
}

/// What a key could not do (LookDBF's `ShowError`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// "File change is forbidden!"
    LookOnly,
    /// "No selected records!"
    NoMarks,
    /// A record not read.
    Read,
    /// "Cannot write file!"
    Write,
}

fn drawn(moved: bool) -> Act {
    if moved { Act::Draw } else { Act::Nothing }
}

impl Look {
    /// A key with the character it types: Enter's line's while it is up, else [`Look::key`]'s.
    pub fn key_typed(&mut self, name: &str, ch: Option<char>) -> Act {
        match self.edit_key(name, ch) {
            Some(act) => act,
            None => self.key(name),
        }
    }

    /// The table changed through a key viewed only says so.
    fn changing(&self, ask: Ask) -> Act {
        if self.options.look_only {
            Act::Ask(Ask::Problem(Problem::LookOnly))
        } else {
            Act::Ask(ask)
        }
    }

    /// A key by its name (FAR's: `Ctrl+PgUp`, `Add` for Grey +).
    pub fn key(&mut self, name: &str) -> Act {
        if let Some(act) = self.edit_keys(name) {
            return act;
        }
        if let Some(act) = self.move_key(name) {
            return act;
        }
        if let Some(act) = self.mark_key(name) {
            return act;
        }
        if let Some(act) = self.column_key(name) {
            return act;
        }
        match name {
            "Esc" | "F10" => Act::Close,
            "F2" => Act::Ask(Ask::Info),
            "F3" | "F4" if self.on_memo() => Act::Ask(Ask::Memo { edit: name == "F4" }),
            "F5" => drawn(self.records.toggle_marked_only()),
            "F6" => Act::Ask(Ask::Sum),
            "F8" => Act::Ask(Ask::Coding),
            "Alt+F8" => Act::Ask(Ask::GoTo),
            "Ctrl+Ins" | "Ctrl+C" => Act::Ask(Ask::Copy),
            "Shift+Enter" => Act::Ask(Ask::Rename),
            "F1" => Act::Ask(Ask::Help),
            "Alt+F1" => Act::Ask(Ask::Configure),
            "Shift+F8" => Act::Ask(Ask::Table),
            "Shift+F6" => Act::Ask(Ask::SaveTemplate),
            "Alt+F6" | "Ctrl+F6" => Act::Ask(Ask::Release {
                delete: name == "Ctrl+F6",
            }),
            "Shift+F10" => Act::Ask(Ask::SaveAndClose),
            _ => Act::Ask(Ask::Key),
        }
    }

    fn edit_keys(&mut self, name: &str) -> Option<Act> {
        Some(match name {
            "Enter" => self.start_edit(),
            "Del" => self.toggle_deleted(),
            "Ctrl+Del" => self.set_null(),
            "Ctrl+D" => self.flag_marked(crate::table::DELETED),
            "Ctrl+I" => self.flag_marked(b' '),
            "F4" if !self.on_memo() => Act::Ask(Ask::Record),
            "Shift+F2" => self.changing(Ask::Header),
            "Ctrl+F2" => self.changing(Ask::Pack),
            "F7" | "Ctrl+F" => Act::Ask(Ask::Search),
            "Alt+F7" => Act::Ask(Ask::Conditions),
            "Shift+F7" => Act::Ask(Ask::Next),
            "F3" if !self.on_memo() => Act::Ask(Ask::Next),
            "Ctrl+F7" => self.changing(Ask::Replace),
            "F9" => Act::Ask(Ask::Export),
            "Shift+F9" => self.changing(Ask::Import),
            _ => return None,
        })
    }

    /// The current field a memo (`M`, `G`, `P` and the like: LookDBF's `F3`/`F4` show it).
    pub fn on_memo(&self) -> bool {
        self.current_field()
            .is_some_and(|field| matches!(field.kind, b'M' | b'G' | b'P'))
    }

    /// PgUp's and PgDn's rows (LookDBF's `sh - 3`).
    fn page_step(&self) -> usize {
        self.page().saturating_sub(1).max(1)
    }

    fn move_key(&mut self, name: &str) -> Option<Act> {
        let step = self.page_step();
        let records = &mut self.records;
        let columns = &mut self.columns;
        let moved = match name {
            "Up" => records.up(1),
            "Down" => records.down(1),
            "PgUp" => records.up(step),
            "PgDn" => records.down(step),
            "Ctrl+PgUp" => records.to_first(),
            "Ctrl+PgDn" => records.to_last(),
            "Ctrl+Home" => records.to_first() | columns.home(),
            "Ctrl+End" => records.to_last() | columns.end(),
            "Left" => columns.left(),
            "Right" => columns.right(),
            "Home" => columns.home(),
            "End" => columns.end(),
            "Tab" => self.next_cell(),
            "Shift+Tab" => self.previous_cell(),
            "Ctrl+Down" => records.next_marked(),
            "Ctrl+Up" => records.previous_marked(),
            _ => return None,
        };
        Some(drawn(moved))
    }

    /// Tab: the next column, past the last one the next record's first.
    fn next_cell(&mut self) -> bool {
        if self.columns.right() {
            return true;
        }
        let moved = self.records.down(1);
        if moved {
            self.columns.home();
        }
        moved
    }

    /// Shift+Tab: the previous column, before the first one the previous record's last.
    fn previous_cell(&mut self) -> bool {
        if self.columns.left() {
            return true;
        }
        let moved = self.records.up(1);
        if moved {
            self.columns.end();
        }
        moved
    }

    fn mark_key(&mut self, name: &str) -> Option<Act> {
        let current = self.records.current();
        match name {
            "Ins" | "Space" => {
                let number = current?;
                let on = !self.records.is_marked(number);
                self.records.set_mark(number, on);
                if !self.records.marked_only() {
                    self.records.down(1);
                }
            }
            "Shift+Down" | "Shift+Up" => {
                self.records.set_mark(current?, true);
                if name == "Shift+Down" {
                    self.records.down(1);
                } else {
                    self.records.up(1);
                }
            }
            "Add" => self.records.mark_all(MarkAll::Set),
            "Subtract" => self.records.mark_all(MarkAll::Clear),
            "Multiply" => self.records.mark_all(MarkAll::Invert),
            "Ctrl+Multiply" => self.mark_deleted(current?),
            _ => return None,
        }
        self.records.marks_changed();
        Some(Act::Draw)
    }

    /// Ctrl+Grey *: the deleted records from `from` to the end marked (LookDBF's `MarkNonActual`).
    fn mark_deleted(&mut self, from: u32) {
        for number in from..=self.table.count {
            let Some(record) = self.record(number) else {
                break;
            };
            if record.first() == Some(&crate::table::DELETED) {
                self.records.set_mark(number, true);
            }
        }
    }

    fn column_key(&mut self, name: &str) -> Option<Act> {
        let columns = &mut self.columns;
        let moved = match name {
            "Shift+Del" => columns.hide(),
            "Shift+Ins" => match columns.hidden.len() {
                0 => false,
                1 => columns.show(0),
                _ => return Some(Act::Ask(Ask::ShowColumn)),
            },
            "Ctrl+Left" => columns.shift(false),
            "Ctrl+Right" => columns.shift(true),
            "Shift+Left" => columns.narrow(),
            "Shift+Right" => columns.widen(),
            "Alt+Left" => columns.scroll(Scroll::Left),
            "Alt+Right" => columns.scroll(Scroll::Right),
            "Alt+Home" => columns.scroll(Scroll::Home),
            "Alt+End" => columns.scroll(Scroll::End),
            _ => return None,
        };
        Some(drawn(moved))
    }

    /// The mouse (LookDBF's `GoMouse`, `TopMouse`): the wheel scrolls a quarter of the screen; a press
    /// on a cell makes it current, on the current one at the top or the bottom row scrolls (a double
    /// click a page); the right button inverts the record's mark; on the names' row the left or the
    /// right half goes to the first or the last column; on the status line's record numbers to the
    /// first or the last record; on the key bar its key.
    pub fn mouse(&mut self, mouse: &MouseEvent) -> Act {
        let quarter = (self.height.saturating_sub(1) / 4).max(1);
        let (x, y) = (usize::from(mouse.x), usize::from(mouse.y));
        match mouse.action {
            MouseAction::Wheel(notches) if notches > 0 => drawn(self.records.up(quarter)),
            MouseAction::Wheel(notches) if notches < 0 => drawn(self.records.down(quarter)),
            MouseAction::Press | MouseAction::Double => {
                let double = mouse.action == MouseAction::Double;
                if y + 1 == self.height {
                    return self.key(&format!("F{}", (x / 8 + 1).min(10)));
                }
                match y {
                    0 => self.status_click(x),
                    1 if x < self.width / 2 => drawn(self.columns.home()),
                    1 => drawn(self.columns.end()),
                    _ => self.cell_click(x, y - 2, mouse.right, double),
                }
            }
            _ => Act::Nothing,
        }
    }

    fn status_click(&mut self, x: usize) -> Act {
        let w_rec = self.number_width();
        if x + w_rec + 1 >= self.width {
            drawn(self.records.to_last())
        } else if x + w_rec * 2 + 1 >= self.width {
            drawn(self.records.to_first())
        } else {
            Act::Nothing
        }
    }

    fn cell_click(&mut self, x: usize, row: usize, right: bool, double: bool) -> Act {
        if self.records.is_empty() || row + FRAME_ROWS > self.height {
            return Act::Nothing;
        }
        let row = row.min(self.records.bottom());
        let column = self.columns.at_x(x.saturating_sub(self.lead()));
        let mut changed = false;
        if right && let Some(number) = self.records.at(self.records.top + row) {
            let on = !self.records.is_marked(number);
            self.records.set_mark(number, on);
            changed = true;
        }
        let here = row == self.records.row && column == Some(self.columns.current);
        let moved = if here {
            let step = if double { self.page_step() } else { 1 };
            if row == 0 {
                self.records.up(step)
            } else if row == self.records.bottom() {
                self.records.down(step)
            } else {
                false
            }
        } else {
            self.records.row = row;
            if let Some(column) = column {
                self.columns.set_current(column);
            }
            true
        };
        if changed {
            self.records.marks_changed();
        }
        drawn(moved || changed)
    }
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
