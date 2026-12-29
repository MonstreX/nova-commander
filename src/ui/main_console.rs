//! The console the program draws on: on Windows its main screen, the user's own, as FAR (ADR-0044) -
//! never cleared by a sequence, which would push what it shows into the user's scrollback -, elsewhere
//! the terminal's alternate one.

use std::io::{self, Stdout, Write};

use ratatui::Terminal;
use ratatui::backend::{Backend, ClearType, CrosstermBackend, WindowSize};
use ratatui::buffer::Cell;
use ratatui::crossterm::event::EnableFocusChange;
use ratatui::layout::{Position, Size};
use ratatui::style::Modifier;

use super::old_console;
use super::user_cells::KeptBlocks;
use crate::platform::{self, user_console};

pub type MainTerminal = Terminal<ConsoleBackend>;

/// The console made ready to draw on; a failure or a panic on the UI's thread gives it back.
pub fn begin() -> io::Result<MainTerminal> {
    let begun = make_ready();
    if begun.is_err() {
        // The failure itself is what is told.
        let _ = end();
    }
    begun
}

fn make_ready() -> io::Result<MainTerminal> {
    if user_console::DRAWS_ON_USER_SCREEN {
        user_console::begin_console_output()?;
        user_console::show_program_window()?;
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // The panic itself is what is told.
            let _ = end();
            hook(info);
        }));
    } else {
        ratatui::try_init()?;
    }
    let mut terminal = Terminal::new(ConsoleBackend(CrosstermBackend::new(io::stdout())))?;
    draw_anew(&mut terminal);
    // Focus reports (`\x1b[?1004h`) let Windows Terminal tell us when another window is active, so the
    // modifiers held here are let go; classic conhost sends focus events anyway.
    // One before Windows 10 does too, and would show the sequence as text.
    if user_console::takes_sequences() {
        ratatui::crossterm::execute!(io::stdout(), EnableFocusChange)?;
    }
    Ok(terminal)
}

/// The console given back: what is on it stays, the cursor on its last row. Nothing is to be drawn
/// after it.
pub fn end() -> io::Result<()> {
    if user_console::DRAWS_ON_USER_SCREEN {
        user_console::give_console();
        user_console::set_plain_colours();
        user_console::set_screen_cursor(0, u16::MAX)
    } else {
        ratatui::try_restore()
    }
}

/// The next draw sends every cell: the console shows something else than what was drawn last.
pub fn draw_anew<B: Backend>(terminal: &mut Terminal<B>) {
    for cell in &mut terminal.current_buffer_mut().content {
        // No drawn cell is this one.
        cell.set_symbol("\u{FFFD}").modifier = Modifier::all();
    }
    terminal.swap_buffers();
}

/// ratatui's backend, but for clearing the user's own screen.
pub struct ConsoleBackend(CrosstermBackend<Stdout>);

/// The console before Windows 10: its own calls draw, a sequence would be text on it.
fn is_old_console() -> bool {
    user_console::DRAWS_ON_USER_SCREEN && !user_console::takes_sequences()
}

impl Write for ConsoleBackend {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Write::flush(&mut self.0)
    }
}

impl Backend for ConsoleBackend {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        if is_old_console() {
            let colors = platform::process::console_colors().unwrap_or_default();
            return old_console::draw(content, &colors, user_console::write_console_row);
        }
        let mut kept = KeptBlocks::default();
        self.0
            .draw(content.inspect(|&(x, y, cell)| kept.add(x, y, cell)))?;
        let kept = kept.finish();
        if !kept.is_empty() {
            Write::flush(&mut self.0)?;
        }
        for block in kept {
            let (bottom, right) = (block.bottom() - 1, block.right() - 1);
            user_console::show_exact_cells(block.y, block.x, bottom, right);
        }
        Ok(())
    }

    fn append_lines(&mut self, count: u16) -> io::Result<()> {
        self.0.append_lines(count)
    }

    // The cursor by the console's own call: a sequence would be text for a console given back.
    fn hide_cursor(&mut self) -> io::Result<()> {
        if !user_console::DRAWS_ON_USER_SCREEN {
            return self.0.hide_cursor();
        }
        Write::flush(&mut self.0)?;
        user_console::show_console_cursor(false);
        Ok(())
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        if !user_console::DRAWS_ON_USER_SCREEN {
            return self.0.show_cursor();
        }
        Write::flush(&mut self.0)?;
        user_console::show_console_cursor(true);
        Ok(())
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        self.0.get_cursor_position()
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        if is_old_console() {
            let Position { x, y } = position.into();
            return user_console::set_screen_cursor(x, y);
        }
        self.0.set_cursor_position(position)
    }

    fn clear(&mut self) -> io::Result<()> {
        self.clear_region(ClearType::All)
    }

    fn clear_region(&mut self, region: ClearType) -> io::Result<()> {
        if user_console::DRAWS_ON_USER_SCREEN && region == ClearType::All {
            Write::flush(&mut self.0)?;
            user_console::clear_console_screen()
        } else {
            self.0.clear_region(region)
        }
    }

    fn size(&self) -> io::Result<Size> {
        self.0.size()
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        self.0.window_size()
    }

    fn flush(&mut self) -> io::Result<()> {
        Backend::flush(&mut self.0)
    }
}

#[cfg(test)]
mod tests {
    use ratatui::backend::TestBackend;

    use super::*;

    #[test]
    fn after_the_console_was_written_to_every_cell_is_sent() {
        let mut terminal = Terminal::new(TestBackend::new(3, 1)).unwrap();
        let draw = |terminal: &mut Terminal<TestBackend>| {
            terminal
                .draw(|frame| frame.render_widget("a", frame.area()))
                .unwrap();
        };
        draw(&mut terminal);
        // Someone else's text, which the program knows nothing of.
        let foreign = Cell::new("x");
        let cells = [(0, 0, &foreign), (2, 0, &foreign)];
        terminal.backend_mut().draw(cells.into_iter()).unwrap();
        draw(&mut terminal);
        terminal.backend().assert_buffer_lines(["x x"]);

        draw_anew(&mut terminal);
        draw(&mut terminal);
        terminal.backend().assert_buffer_lines(["a  "]);
    }
}
