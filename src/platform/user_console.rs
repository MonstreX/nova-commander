//! The program's own console as the user screen (ADR-0044): what it shows, as the system tells it -
//! FAR's saved user screen (`savescr.cpp`), shown again under the panels and by Ctrl+O - and giving the
//! console to a command and taking it back. Where a shell in a pseudo terminal runs the command line
//! (Linux, far2l's way: `process::COMMANDS_IN_SHELL`) there is nothing of this.

pub use super::os::{
    DRAWS_ON_USER_SCREEN, begin_console_output, clear_console_screen, fit_to_window, give_console,
    is_console_lost, is_program_window_shown, keep_exact_screen, make_room, read_console_screen,
    renew_console, scroll_console, send_sequence, set_plain_colours, set_screen_cursor,
    show_console_cursor, show_exact_cells, show_program_window, take_console, takes_sequences,
    wait_console_key, with_sequences, write_console, write_console_row, write_console_screen,
};

/// One cell of the console: a UTF-16 unit and the console's attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsoleCell {
    pub unit: u16,
    pub attributes: u16,
}

/// The second half of a wide character (`COMMON_LVB_TRAILING_BYTE`).
const TRAILING: u16 = 0x0200;
/// Light grey on black, and nothing in it.
const EMPTY: ConsoleCell = ConsoleCell {
    unit: 0x20,
    attributes: 0x07,
};

impl ConsoleCell {
    /// The character's colour, 0 to 15 in the console's order (blue is 1).
    pub fn foreground(self) -> u8 {
        self.attributes.to_le_bytes()[0] & 0x0F
    }

    /// The background's, as [`Self::foreground`].
    pub fn background(self) -> u8 {
        self.attributes.to_le_bytes()[0] >> 4
    }

    /// Whether it belongs to the wide character before it.
    pub fn is_trailing(self) -> bool {
        self.attributes & TRAILING != 0
    }
}

/// The program's part of the console, row by row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConsoleScreen {
    pub columns: u16,
    pub rows: u16,
    pub cells: Vec<ConsoleCell>,
}

impl ConsoleScreen {
    pub fn row(&self, row: u16) -> &[ConsoleCell] {
        let columns = usize::from(self.columns);
        let first = usize::from(row) * columns;
        self.cells.get(first..first + columns).unwrap_or_default()
    }

    /// The empty rows at the bottom, `most` of them looked at (FAR's `NumberOfEmptyLines`).
    pub fn empty_rows_at_bottom(&self, most: u16) -> u16 {
        let empty = (self.rows.saturating_sub(most)..self.rows)
            .rev()
            .take_while(|&row| self.row(row).iter().all(|cell| cell.unit == EMPTY.unit))
            .count();
        u16::try_from(empty).unwrap_or(most)
    }

    /// The last `rows` rows emptied: the command line's and the key bar's place.
    pub fn with_empty_bottom(&self, rows: u16) -> Self {
        let mut emptied = self.clone();
        let kept = usize::from(self.rows.saturating_sub(rows)) * usize::from(self.columns);
        if let Some(bottom) = emptied.cells.get_mut(kept..) {
            bottom.fill(EMPTY);
        }
        emptied
    }

    /// The screen after the console took another size (FAR's `SaveScreen::Resize`): the last rows stay
    /// at the bottom, what is new is empty.
    pub fn resized(&self, columns: u16, rows: u16) -> Self {
        let mut cells = vec![EMPTY; usize::from(columns) * usize::from(rows)];
        let width = usize::from(self.columns.min(columns));
        for up in 1..=self.rows.min(rows) {
            let first = usize::from(rows - up) * usize::from(columns);
            cells[first..first + width].copy_from_slice(&self.row(self.rows - up)[..width]);
        }
        Self {
            columns,
            rows,
            cells,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(rows: &[&str]) -> ConsoleScreen {
        let columns = rows[0].len();
        ConsoleScreen {
            columns: u16::try_from(columns).unwrap(),
            rows: u16::try_from(rows.len()).unwrap(),
            cells: rows
                .iter()
                .flat_map(|row| row.encode_utf16())
                .map(|unit| ConsoleCell { unit, ..EMPTY })
                .collect(),
        }
    }

    fn text(screen: &ConsoleScreen) -> Vec<String> {
        (0..screen.rows)
            .map(|row| {
                let units: Vec<u16> = screen.row(row).iter().map(|cell| cell.unit).collect();
                String::from_utf16_lossy(&units)
            })
            .collect()
    }

    #[test]
    fn a_cell_tells_its_colours_and_a_wide_character_s_second_half() {
        let cell = ConsoleCell {
            unit: 0x41,
            attributes: 0x021E,
        };
        assert_eq!((cell.foreground(), cell.background()), (14, 1));
        assert!(cell.is_trailing());
        assert!(!EMPTY.is_trailing());
    }

    #[test]
    fn the_empty_rows_are_counted_from_the_bottom_no_more_than_asked() {
        let shown = screen(&["ab ", "   ", "c  ", "   ", "   "]);
        assert_eq!(shown.empty_rows_at_bottom(3), 2);
        assert_eq!(shown.empty_rows_at_bottom(1), 1);
        assert_eq!(screen(&["   ", "  x"]).empty_rows_at_bottom(2), 0);
        assert_eq!(screen(&["   ", "   "]).empty_rows_at_bottom(5), 2);
    }

    #[test]
    fn another_size_keeps_the_last_rows_at_the_bottom() {
        let shown = screen(&["one", "two"]);
        assert_eq!(text(&shown.resized(4, 3)), ["    ", "one ", "two "]);
        assert_eq!(text(&shown.resized(2, 1)), ["tw"]);
    }

    #[test]
    fn the_command_line_s_and_the_key_bar_s_rows_are_emptied() {
        let shown = screen(&["one", "two", "six"]);
        assert_eq!(text(&shown.with_empty_bottom(2)), ["one", "   ", "   "]);
        assert_eq!(text(&shown.with_empty_bottom(9)), ["   ", "   ", "   "]);
    }
}
