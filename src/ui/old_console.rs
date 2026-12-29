//! The screen on a console that takes no sequences (Windows before 10; ADR-0044): the cells are written
//! as FAR writes them there (`console.cpp`, `WriteOutputNT`), in the console's 16 colours - another
//! colour is the nearest of them (`colormix.cpp`, `FarColorToConsoleColor`).

use std::collections::HashMap;
use std::io;

use ratatui::buffer::Cell;
use ratatui::style::{Color, Modifier};
use unicode_width::UnicodeWidthStr as _;

use super::theme::ConsoleTable;
use crate::platform::user_console::ConsoleCell;

/// The halves of a wide character and an underlined one (`COMMON_LVB_*`).
const LEADING: u16 = 0x0100;
const TRAILING: u16 = 0x0200;
const UNDERSCORE: u16 = 0x8000;
/// The bit of a colour's brightness.
const INTENSE: u8 = 8;

/// The cells that changed, sent by `write` in runs: a run's column and row, its cells.
pub fn draw<'a>(
    content: impl Iterator<Item = (u16, u16, &'a Cell)>,
    table: &ConsoleTable,
    mut write: impl FnMut(u16, u16, &[ConsoleCell]) -> io::Result<()>,
) -> io::Result<()> {
    let mut colors = Colors {
        table,
        nearest: HashMap::new(),
    };
    let (mut column, mut row) = (0, 0);
    let mut run: Vec<ConsoleCell> = Vec::new();
    for (x, y, cell) in content {
        let next = usize::from(column) + run.len();
        if !run.is_empty() && (y != row || usize::from(x) != next) {
            write(column, row, &run)?;
            run.clear();
        }
        if run.is_empty() {
            (column, row) = (x, y);
        }
        run.extend(console_cells(cell, colors.attributes(cell)));
    }
    if run.is_empty() {
        return Ok(());
    }
    write(column, row, &run)
}

/// A cell as the console has it: two for a wide character. A character of two UTF-16 units needs two.
fn console_cells(cell: &Cell, attributes: u16) -> impl Iterator<Item = ConsoleCell> {
    let symbol = cell.symbol();
    let character = (symbol.chars().next())
        .filter(|ch| !ch.is_control())
        .unwrap_or(' ');
    let mut units = [0; 2];
    let pair = character.encode_utf16(&mut units).len() == 2;
    let (first, second) = if symbol.width() < 2 {
        let unit = if pair { 0xFFFD } else { units[0] };
        (ConsoleCell { unit, attributes }, None)
    } else {
        let half = |unit, flag| ConsoleCell {
            unit,
            attributes: attributes | flag,
        };
        let last = if pair { units[1] } else { units[0] };
        (half(units[0], LEADING), Some(half(last, TRAILING)))
    };
    std::iter::once(first).chain(second)
}

struct Colors<'a> {
    /// The console's colours, red before blue as the sequences count them.
    table: &'a ConsoleTable,
    nearest: HashMap<(u8, u8, u8), u8>,
}

impl Colors<'_> {
    fn attributes(&mut self, cell: &Cell) -> u16 {
        let mut text = self.index(cell.fg).unwrap_or(7);
        let mut ground = self.index(cell.bg).unwrap_or(0);
        if text == ground && cell.fg != cell.bg {
            // FAR: unreadable; the background is the more visible, so the text's is changed.
            text ^= INTENSE;
        }
        if cell.modifier.contains(Modifier::BOLD) {
            text |= INTENSE;
        }
        if cell.modifier.contains(Modifier::DIM) {
            text &= !INTENSE;
        }
        if cell.modifier.contains(Modifier::REVERSED) {
            (text, ground) = (ground, text);
        }
        if cell.modifier.contains(Modifier::HIDDEN) {
            text = ground;
        }
        let mut attributes = u16::from(console_order(ground) << 4 | console_order(text));
        if cell.modifier.contains(Modifier::UNDERLINED) {
            attributes |= UNDERSCORE;
        }
        attributes
    }

    /// The colour's place among the 16; none for the console's own.
    fn index(&mut self, color: Color) -> Option<u8> {
        Some(match color {
            Color::Reset => return None,
            Color::Black => 0,
            Color::Red => 1,
            Color::Green => 2,
            Color::Yellow => 3,
            Color::Blue => 4,
            Color::Magenta => 5,
            Color::Cyan => 6,
            Color::Gray => 7,
            Color::DarkGray => 8,
            Color::LightRed => 9,
            Color::LightGreen => 10,
            Color::LightYellow => 11,
            Color::LightBlue => 12,
            Color::LightMagenta => 13,
            Color::LightCyan => 14,
            Color::White => 15,
            Color::Indexed(index @ 0..=15) => index,
            Color::Indexed(index) => self.closest(of_the_256(index)),
            Color::Rgb(red, green, blue) => self.closest((red, green, blue)),
        })
    }

    /// The nearest of the 16 (FAR's `get_closest_palette_index`).
    fn closest(&mut self, color: (u8, u8, u8)) -> u8 {
        let table = self.table;
        *self.nearest.entry(color).or_insert_with(|| {
            let part = |one: u8, other: u8| u32::from(one.abs_diff(other)).pow(2);
            let distance =
                |of: &(u8, u8, u8)| part(of.0, color.0) + part(of.1, color.1) + part(of.2, color.2);
            (0u8..)
                .zip(table)
                .min_by_key(|(_, of)| distance(of))
                .map_or(0, |(index, _)| index)
        })
    }
}

/// The colours 16 to 255 of a terminal: a cube of six steps, then 24 greys.
fn of_the_256(index: u8) -> (u8, u8, u8) {
    if index >= 232 {
        let grey = 8 + (index - 232) * 10;
        return (grey, grey, grey);
    }
    let step = |step: u8| if step == 0 { 0 } else { 55 + step * 40 };
    let index = index - 16;
    (step(index / 36), step(index / 6 % 6), step(index % 6))
}

/// The console counts blue as 1 and red as 4.
fn console_order(index: u8) -> u8 {
    index & 0b1010 | (index & 1) << 2 | (index & 4) >> 2
}

#[cfg(test)]
mod tests {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::style::Style;

    use super::*;

    /// Windows 7's own table.
    const TABLE: ConsoleTable = [
        (0, 0, 0),
        (128, 0, 0),
        (0, 128, 0),
        (128, 128, 0),
        (0, 0, 128),
        (128, 0, 128),
        (0, 128, 128),
        (192, 192, 192),
        (128, 128, 128),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (0, 0, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];

    fn attributes(style: Style) -> u16 {
        let mut cell = Cell::EMPTY;
        cell.set_style(style);
        let mut colors = Colors {
            table: &TABLE,
            nearest: HashMap::new(),
        };
        colors.attributes(&cell)
    }

    #[test]
    fn the_colours_are_the_consoles_or_the_nearest_of_them() {
        let style = Style::new().fg(Color::LightCyan).bg(Color::Blue);
        assert_eq!(attributes(style), 0x1B, "FAR's panel");
        assert_eq!(attributes(Style::reset()), 0x07);
        let near = Style::new()
            .fg(Color::Rgb(250, 240, 20))
            .bg(Color::Rgb(5, 5, 120));
        assert_eq!(attributes(near), 0x1E);
        let of_256 = Style::new().fg(Color::Indexed(196)).bg(Color::Indexed(244));
        assert_eq!(attributes(of_256), 0x8C);
        assert_eq!(
            (of_the_256(16), of_the_256(231)),
            ((0, 0, 0), (255, 255, 255))
        );
        assert_eq!(of_the_256(255), (238, 238, 238));
    }

    #[test]
    fn a_text_stays_readable_and_the_styles_are_shown() {
        let close = Style::new().fg(Color::Rgb(10, 10, 130)).bg(Color::Blue);
        assert_eq!(attributes(close), 0x19, "FAR's: the text made brighter");
        let same = Style::new().fg(Color::Blue).bg(Color::Blue);
        assert_eq!(attributes(same), 0x11, "meant to be unseen");
        let plain = Style::new().fg(Color::Red).bg(Color::Black);
        assert_eq!(attributes(plain.bold()), 0x0C);
        assert_eq!(attributes(plain.reversed()), 0x40);
        assert_eq!(attributes(plain.underlined()), 0x8004);
        assert_eq!(attributes(plain.hidden()), 0x00);
        let bright = Style::new().fg(Color::LightRed);
        assert_eq!(attributes(bright.dim()), 0x04);
    }

    #[test]
    fn what_changed_is_written_in_runs() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 9, 2));
        buffer.set_string(0, 0, "ab字c", Style::new());
        buffer.set_string(2, 1, "😀z\u{7}", Style::new());
        let sent = [(0, 0), (1, 0), (2, 0), (4, 0), (7, 0), (2, 1), (4, 1)];
        let cells = sent.iter().map(|&(x, y)| (x, y, &buffer[(x, y)]));
        let mut written = Vec::new();
        draw(cells, &TABLE, |x, y, run| {
            let units: Vec<u16> = run.iter().map(|cell| cell.unit).collect();
            let flags: Vec<u16> = run.iter().map(|cell| cell.attributes >> 8).collect();
            written.push((x, y, String::from_utf16_lossy(&units), flags));
            Ok(())
        })
        .unwrap();
        let row = |x, y, text: &str, flags: &[u16]| (x, y, text.to_string(), flags.to_vec());
        assert_eq!(
            written,
            [
                row(0, 0, "ab字字c", &[0, 0, 1, 2, 0]),
                row(7, 0, " ", &[0]),
                row(2, 1, "😀z", &[1, 2, 0]),
            ]
        );
    }

    #[test]
    fn a_character_one_cell_cannot_hold_is_replaced_and_a_failure_is_told() {
        let mut cell = Cell::EMPTY;
        cell.set_symbol("\u{1D400}");
        let units: Vec<u16> = console_cells(&cell, 7).map(|cell| cell.unit).collect();
        assert_eq!(units, [0xFFFD]);
        let failed = draw([(0, 0, &cell)].into_iter(), &TABLE, |_, _, _| {
            Err(io::ErrorKind::BrokenPipe.into())
        });
        assert_eq!(failed.unwrap_err().kind(), io::ErrorKind::BrokenPipe);
        draw(std::iter::empty(), &TABLE, |_, _, _| {
            panic!("nothing to write")
        })
        .unwrap();
    }
}
