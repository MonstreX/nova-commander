//! The cells of the program's own console as they were read from it (FAR's user screen under the
//! panels, ADR-0044): each where it was, in the console's 16 colours, all that can be read. What it had
//! exactly the console itself keeps, and puts back over the cells that are marked for it (FAR's
//! `FCF_FOREIGN` and `unstash_output`).

use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use unicode_width::UnicodeWidthStr as _;

use crate::platform::user_console::{ConsoleCell, ConsoleScreen};

/// The mark of a cell the console can show as it was: a bit no style has.
const KEPT: Modifier = Modifier::from_bits_retain(1 << 15);

/// `screen`'s cells inside `area`, which is a part of the console's screen: a cell goes where it was,
/// marked when the console keeps it `exact`.
pub fn draw(buffer: &mut Buffer, area: Rect, screen: &ConsoleScreen, exact: bool) {
    let columns = area.x..area.right().min(screen.columns);
    for y in area.y..area.bottom().min(screen.rows) {
        let row = screen.row(y);
        for x in columns.clone() {
            if let Some(target) = buffer.cell_mut((x, y)) {
                show(target, row, usize::from(x));
                target.modifier.set(KEPT, exact);
            }
        }
    }
}

/// The mark taken off the cells something was drawn over since [`draw`]: a shadow, a text.
pub fn unmark_covered(buffer: &mut Buffer, screen: &ConsoleScreen) {
    let area = buffer.area;
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            let Some(cell) = buffer.cell_mut((x, y)).filter(|cell| is_kept(cell)) else {
                continue;
            };
            let mut drawn = Cell::EMPTY;
            if y < screen.rows {
                show(&mut drawn, screen.row(y), usize::from(x));
            }
            drawn.modifier.insert(KEPT);
            if *cell != drawn {
                cell.modifier.remove(KEPT);
            }
        }
    }
}

pub fn is_kept(cell: &Cell) -> bool {
    cell.modifier.contains(KEPT)
}

/// The cells marked among those just sent, as few rectangles; they come row by row, left to right.
#[derive(Default)]
pub struct KeptBlocks {
    done: Vec<Rect>,
    row: Option<Rect>,
}

impl KeptBlocks {
    pub fn add(&mut self, x: u16, y: u16, cell: &Cell) {
        if !is_kept(cell) {
            return;
        }
        // The second half of a wide character is never sent itself.
        let width = u16::try_from(cell.symbol().width()).unwrap_or(1).max(1);
        match &mut self.row {
            Some(row) if row.y == y && row.right() == x => row.width += width,
            _ => {
                self.end_row();
                self.row = Some(Rect::new(x, y, width, 1));
            }
        }
    }

    fn end_row(&mut self) {
        let Some(row) = self.row.take() else {
            return;
        };
        let above = (self.done.iter_mut())
            .find(|done| done.bottom() == row.y && done.x == row.x && done.width == row.width);
        match above {
            Some(done) => done.height += 1,
            None => self.done.push(row),
        }
    }

    pub fn finish(mut self) -> Vec<Rect> {
        self.end_row();
        self.done
    }
}

fn show(target: &mut Cell, row: &[ConsoleCell], column: usize) {
    let Some(&cell) = row.get(column) else {
        return;
    };
    target.reset();
    target.set_fg(color(cell.foreground()));
    target.set_bg(color(cell.background()));
    if !cell.is_trailing() {
        let mut encoded = [0; 4];
        target.set_symbol(symbol(cell.unit).encode_utf8(&mut encoded));
    }
}

/// A half of a pair or a control character stands for nothing that can be written: a space.
fn symbol(unit: u16) -> char {
    char::from_u32(u32::from(unit))
        .filter(|symbol| !symbol.is_control())
        .unwrap_or(' ')
}

/// The console counts blue as 1 and red as 4, the sequences the other way round.
fn color(index: u8) -> Color {
    Color::Indexed(index & 0b1010 | (index & 1) << 2 | (index & 4) >> 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> ConsoleScreen {
        let cell = |unit: char, attributes| ConsoleCell {
            unit: u16::try_from(u32::from(unit)).unwrap(),
            attributes,
        };
        ConsoleScreen {
            columns: 3,
            rows: 2,
            cells: vec![
                cell('a', 0x07),
                cell('b', 0x1E),
                cell('\u{7}', 0x07),
                cell('字', 0x010C),
                cell('字', 0x020C),
                cell('z', 0x07),
            ],
        }
    }

    #[test]
    fn a_cell_goes_where_it_was_in_the_console_s_colours() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 5, 3));
        draw(&mut buffer, Rect::new(1, 0, 4, 3), &screen(), false);
        assert_eq!(buffer[(0, 0)], Cell::EMPTY, "outside the area");
        assert_eq!(buffer[(1, 0)].symbol(), "b");
        assert_eq!(buffer[(1, 0)].fg, Color::Indexed(11), "yellow");
        assert_eq!(buffer[(1, 0)].bg, Color::Indexed(4), "blue");
        assert_eq!(buffer[(2, 0)].symbol(), " ", "a bell is not rung again");
        assert_eq!(buffer[(2, 1)].symbol(), "z");
        assert_eq!(buffer[(3, 0)], Cell::EMPTY, "outside the console's screen");
    }

    #[test]
    fn what_is_drawn_over_a_kept_cell_takes_its_mark_off() {
        let area = Rect::new(0, 0, 3, 2);
        let mut buffer = Buffer::empty(area);
        draw(&mut buffer, area, &screen(), false);
        assert!(!buffer.content.iter().any(is_kept), "the console has none");
        draw(&mut buffer, area, &screen(), true);
        buffer[(0, 0)].set_symbol("x");
        buffer[(1, 0)].set_bg(Color::Black);
        unmark_covered(&mut buffer, &screen());
        let kept: Vec<bool> = buffer.content.iter().map(is_kept).collect();
        assert_eq!(kept, [false, false, true, true, true, true]);
        assert_eq!(buffer[(0, 0)].modifier, Modifier::empty());
    }

    #[test]
    fn the_cells_sent_are_put_back_by_rectangles() {
        let mut kept = Cell::new("a");
        kept.modifier.insert(KEPT);
        let mut wide = kept.clone();
        wide.set_symbol("字");
        let other = Cell::new("b");
        let mut blocks = KeptBlocks::default();
        for (x, y, cell) in [
            (0, 0, &kept),
            (1, 0, &wide),
            (3, 0, &other),
            (5, 0, &kept),
            (0, 1, &kept),
            (1, 1, &kept),
            (2, 1, &kept),
            (0, 3, &kept),
        ] {
            blocks.add(x, y, cell);
        }
        assert_eq!(
            blocks.finish(),
            [
                Rect::new(0, 0, 3, 2),
                Rect::new(5, 0, 1, 1),
                Rect::new(0, 3, 1, 1)
            ]
        );
    }

    #[test]
    fn a_wide_character_is_written_once() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 3, 2));
        draw(&mut buffer, Rect::new(0, 0, 3, 2), &screen(), false);
        assert_eq!(buffer[(0, 1)].symbol(), "字");
        assert_eq!(buffer[(0, 1)].fg, Color::Indexed(9), "bright red");
        assert_eq!(buffer[(1, 1)].symbol(), " ");
        assert_eq!(buffer[(2, 1)].symbol(), "z");
    }
}
