//! The stubs of the console as the user screen: a terminal's own screen is not the program's to read or
//! to give away (the shell in a pseudo terminal runs the command line: `COMMANDS_IN_SHELL`).

use std::io;

use super::unsupported;
use crate::platform::input::KeyRecord;
use crate::platform::user_console::{ConsoleCell, ConsoleScreen};

/// The program draws on the terminal's alternate screen, its own.
pub const DRAWS_ON_USER_SCREEN: bool = false;

/// Every terminal does.
pub fn takes_sequences() -> bool {
    true
}

pub fn write_console_row(_column: u16, _row: u16, _cells: &[ConsoleCell]) -> io::Result<()> {
    unsupported()
}

pub fn begin_console_output() -> io::Result<()> {
    Ok(())
}

pub fn give_console() {}

pub fn fit_to_window() -> io::Result<()> {
    Ok(())
}

/// Every terminal takes them.
pub fn with_sequences(write: &mut dyn FnMut()) {
    write();
}

pub fn take_console() -> io::Result<()> {
    Ok(())
}

pub fn renew_console() -> io::Result<()> {
    unsupported()
}

pub fn is_console_lost() -> bool {
    false
}

pub fn wait_console_key() -> io::Result<KeyRecord> {
    unsupported()
}

pub fn show_program_window() -> io::Result<bool> {
    Ok(false)
}

pub fn is_program_window_shown() -> bool {
    true
}

pub fn scroll_console(_lines: i32) -> io::Result<bool> {
    Ok(false)
}

pub fn read_console_screen() -> io::Result<ConsoleScreen> {
    unsupported()
}

pub fn write_console_screen(_screen: &ConsoleScreen) -> io::Result<()> {
    unsupported()
}

pub fn clear_console_screen() -> io::Result<()> {
    unsupported()
}

pub fn write_console(_text: &str) -> io::Result<()> {
    unsupported()
}

pub fn make_room(_rows: u16) -> io::Result<bool> {
    unsupported()
}

pub fn set_screen_cursor(_column: u16, _row: u16) -> io::Result<()> {
    unsupported()
}

pub fn show_console_cursor(_shown: bool) {}

pub fn set_plain_colours() {}

pub fn send_sequence(_sequence: &str) {}

pub fn keep_exact_screen() {}

pub fn show_exact_cells(_top: u16, _left: u16, _bottom: u16, _right: u16) {}
