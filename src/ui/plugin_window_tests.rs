//! A plugin's window drawn (ADR-0038): its cells and colours, a role the theme does not give in its
//! default, a wide character taking two cells.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Color;

use super::*;
use crate::plugin_host::plugin_window::Frame as Cells;

fn drawn(cells: Vec<Cell>, width: u16, roles: &[(String, String)]) -> ratatui::buffer::Buffer {
    let window = PluginWindow::shown_for_tests(
        "dbf",
        Cells {
            width,
            height: 1,
            cells,
        },
    );
    let mut terminal = Terminal::new(TestBackend::new(6, 2)).unwrap();
    terminal
        .draw(|frame| {
            let area = frame.area();
            let _ = draw(frame, area, &window, Some(roles));
        })
        .unwrap();
    terminal.backend().buffer().clone()
}

#[test]
fn cells_come_in_their_colours() {
    let red = Cell {
        ch: 'A',
        fg: CellColor::Rgb(255, 0, 0),
        bg: CellColor::Index(1),
        ..Cell::BLANK
    };
    let role = Cell {
        ch: 'B',
        fg: CellColor::Role(0),
        bg: CellColor::Role(0),
        ..Cell::BLANK
    };
    let roles = vec![("currentField".to_string(), "yellow on red".to_string())];
    let buffer = drawn(vec![red, role], 2, &roles);
    let a = &buffer[(0, 0)];
    assert_eq!(a.symbol(), "A");
    assert_eq!(a.fg, Color::Rgb(255, 0, 0));
    assert_eq!(a.bg, Color::Blue, "FAR's 1 is blue");
    let b = &buffer[(1, 0)];
    assert_eq!(b.symbol(), "B");
    assert_eq!(
        (b.fg, b.bg),
        (Color::LightYellow, Color::Red),
        "the default"
    );
    assert_eq!(buffer[(3, 1)].symbol(), " ", "outside the frame: blank");
}

#[test]
fn a_wide_character_takes_the_next_cell() {
    let wide = Cell {
        ch: '漢',
        ..Cell::BLANK
    };
    let after = Cell {
        ch: 'x',
        ..Cell::BLANK
    };
    let buffer = drawn(vec![wide, after, after], 3, &[]);
    assert_eq!(buffer[(0, 0)].symbol(), "漢");
    assert_eq!(buffer[(2, 0)].symbol(), "x");
}
