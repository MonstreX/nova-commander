//! The program's own console as FAR's user screen (ADR-0044; `console.cpp`, `interf.cpp`,
//! `execute.cpp`): the program draws in the lowest window of the console's buffer, a command gets the
//! console with the modes it had, and what the command left there is read back and shown again under the
//! panels. The buffer above that window is the user's own scrollback, never written to.

use std::io;
use std::ptr::null;
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{
    CHAR_INFO, CHAR_INFO_0, CONSOLE_CURSOR_INFO, CONSOLE_SCREEN_BUFFER_INFO, COORD,
    ENABLE_LVB_GRID_WORLDWIDE, ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING,
    ENABLE_WRAP_AT_EOL_OUTPUT, FillConsoleOutputAttribute, FillConsoleOutputCharacterW,
    FlushConsoleInputBuffer, GetConsoleCursorInfo, GetConsoleMode, GetConsoleScreenBufferInfo,
    GetStdHandle, ReadConsoleOutputW, SMALL_RECT, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    SetConsoleActiveScreenBuffer, SetConsoleCursorInfo, SetConsoleCursorPosition, SetConsoleMode,
    SetConsoleScreenBufferSize, SetConsoleTextAttribute, SetConsoleWindowInfo, SetStdHandle,
    WriteConsoleOutputW, WriteConsoleW,
};

use super::console_input::{give_console_input, input_handle, take_console_input};
use crate::platform::user_console::{ConsoleCell, ConsoleScreen};

/// The program draws in the console's main screen here, the user's own: never to be cleared by a
/// sequence, which would push what it shows into the scrollback.
pub const DRAWS_ON_USER_SCREEN: bool = true;

/// FAR's `MAXSIZE`: old systems keep a static buffer inside `ReadConsoleOutputW` and
/// `WriteConsoleOutputW`, so a big screen goes in parts of at most so many cells.
const MOST_CELLS: usize = 32768 / size_of::<CHAR_INFO>();
/// Light grey on black, what a console starts with (FAR's `COL_COMMANDLINEUSERSCREEN`).
const PLAIN: u16 = 0x07;
/// The first Windows 10 whose console takes 24-bit colours; the ones before - Server 2016 too - take some
/// sequences only and are drawn on as Windows 7's (FAR's `IsVtSupported`).
const FIRST_FULL_SEQUENCES: u32 = 14931;
/// FAR's `SERVICE_PAGE_NUMBER`: the page of the console the user screen's cells are kept on.
const KEPT_PAGE: u8 = 3;

/// What the console had before the program: every command gets it back, and the user at the end (FAR's
/// `InitialConsoleMode`, `InitialCursorInfo`).
static INITIAL: Mutex<Option<Initial>> = Mutex::new(None);

#[derive(Clone, Copy)]
struct Initial {
    output: u32,
    cursor_size: u32,
}

pub(super) fn output() -> HANDLE {
    // SAFETY: no pointers.
    unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }
}

pub(super) fn checked(done: i32) -> io::Result<()> {
    if done == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

pub(super) fn info() -> io::Result<CONSOLE_SCREEN_BUFFER_INFO> {
    // SAFETY: an all-zero CONSOLE_SCREEN_BUFFER_INFO is a valid value of this plain C struct.
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: `info` is a live local of the right type; an invalid handle makes the call fail.
    checked(unsafe { GetConsoleScreenBufferInfo(output(), &raw mut info) })?;
    Ok(info)
}

/// Where the program's screen lies in the console's buffer: the buffer's last rows, as many as the
/// window has (FAR's `GetDelta`, its window mode).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    top: i16,
    pub columns: i16,
    pub rows: i16,
}

fn place_in(buffer: COORD, window: SMALL_RECT) -> Place {
    let rows = window.Bottom - window.Top + 1;
    Place {
        top: buffer.Y - rows,
        columns: window.Right - window.Left + 1,
        rows,
    }
}

pub(super) fn place() -> io::Result<Place> {
    let info = info()?;
    Ok(place_in(info.dwSize, info.srWindow))
}

/// The buffer's row the program's screen begins at: the mouse is told in the buffer's cells.
pub(super) fn screen_top() -> i16 {
    place().map_or(0, |place| place.top)
}

fn set_cursor(x: i16, y: i16) -> io::Result<()> {
    // SAFETY: plain values; a place outside the buffer makes the call fail.
    checked(unsafe { SetConsoleCursorPosition(output(), COORD { X: x, Y: y }) })
}

/// The console's window moved down to the buffer's end, where the program draws (FAR's
/// `ResetViewportPosition`: the cursor sent to the last row takes the window along). The user may have
/// scrolled it up. The cursor stays where it was when that is on the screen. Whether it moved.
pub fn show_program_window() -> io::Result<bool> {
    let info = info()?;
    let place = place_in(info.dwSize, info.srWindow);
    if info.srWindow.Left == 0 && info.srWindow.Top == place.top {
        return Ok(false);
    }
    let cursor = info.dwCursorPosition;
    set_cursor(0, info.dwSize.Y - 1)?;
    if cursor.Y >= place.top && cursor.X < place.columns {
        set_cursor(cursor.X, cursor.Y)?;
    }
    Ok(true)
}

/// Whether the console's window is where the program draws (FAR's `IsViewportShifted`, the other way
/// round): not while the user reads the scrollback.
pub fn is_program_window_shown() -> bool {
    info().map_or(true, |info| {
        info.srWindow.Left == 0 && info.srWindow.Bottom + 1 == info.dwSize.Y
    })
}

/// The cursor put at a cell of the program's screen.
pub fn set_screen_cursor(column: u16, row: u16) -> io::Result<()> {
    let place = place()?;
    let x = i16::try_from(column).unwrap_or(i16::MAX);
    let y = i16::try_from(row).unwrap_or(i16::MAX);
    set_cursor(
        x.min(place.columns - 1).max(0),
        place.top + y.min(place.rows - 1).max(0),
    )
}

/// What the console had before the program is another console's now.
pub(super) fn forget_initial() {
    if let Ok(mut initial) = INITIAL.lock() {
        *initial = None;
    }
}

/// What the program's part of the console shows now (FAR's `FillBuf` and `TakeSnapshot`): the
/// characters with their 16 colours, all the system tells of them.
pub fn read_console_screen() -> io::Result<ConsoleScreen> {
    let place = place()?;
    let columns = usize::try_from(place.columns).unwrap_or(0).max(1);
    let rows = usize::try_from(place.rows).unwrap_or(0);
    let mut cells = Vec::with_capacity(columns * rows);
    for part in parts(place, rows, columns) {
        // SAFETY: CHAR_INFO is plain data for which all zeroes is a valid value.
        let mut read: Vec<CHAR_INFO> = vec![unsafe { std::mem::zeroed() }; columns * part.count];
        let mut region = part.region;
        // SAFETY: `read` has room for the part's cells and `region` is a live local of its size.
        checked(unsafe {
            ReadConsoleOutputW(
                output(),
                read.as_mut_ptr(),
                part.size,
                COORD { X: 0, Y: 0 },
                &raw mut region,
            )
        })?;
        cells.extend(read.iter().map(|cell| ConsoleCell {
            // SAFETY: the wide call fills the union's UTF-16 member.
            unit: unsafe { cell.Char.UnicodeChar },
            attributes: cell.Attributes,
        }));
    }
    Ok(ConsoleScreen {
        columns: u16::try_from(columns).unwrap_or(u16::MAX),
        rows: u16::try_from(rows).unwrap_or(u16::MAX),
        cells,
    })
}

/// `screen` written over the program's part of the console, from its top left.
pub fn write_console_screen(screen: &ConsoleScreen) -> io::Result<()> {
    let place = place()?;
    let columns = usize::from(screen.columns).max(1);
    let shown = Place {
        columns: i16::try_from(columns).unwrap_or(i16::MAX),
        ..place
    };
    let rows = usize::from(screen.rows).min(usize::try_from(place.rows).unwrap_or(0));
    for part in parts(shown, rows, columns) {
        let first = part.first * columns;
        let cells: Vec<CHAR_INFO> = screen.cells[first..first + part.count * columns]
            .iter()
            .map(char_info)
            .collect();
        let mut region = part.region;
        // SAFETY: `cells` holds the part's cells and `region` is a live local of its size.
        checked(unsafe {
            WriteConsoleOutputW(
                output(),
                cells.as_ptr(),
                part.size,
                COORD { X: 0, Y: 0 },
                &raw mut region,
            )
        })?;
    }
    Ok(())
}

/// `cells` written in a row of the program's screen, from a column to the right (FAR's
/// `WriteOutputNT`).
pub fn write_console_row(column: u16, row: u16, cells: &[ConsoleCell]) -> io::Result<()> {
    let top = place()?.top;
    let written: Vec<CHAR_INFO> = cells.iter().map(char_info).collect();
    let limited = |value: usize| i16::try_from(value).unwrap_or(i16::MAX);
    let (left, y) = (limited(column.into()), top + limited(row.into()));
    let size = COORD {
        X: limited(written.len()),
        Y: 1,
    };
    let mut region = SMALL_RECT {
        Left: left,
        Top: y,
        Right: left.saturating_add(size.X - 1),
        Bottom: y,
    };
    // SAFETY: `written` holds the row's cells and `region` is a live local; what is outside the
    // console's buffer is left out.
    checked(unsafe {
        WriteConsoleOutputW(
            output(),
            written.as_ptr(),
            size,
            COORD { X: 0, Y: 0 },
            &raw mut region,
        )
    })
}

fn char_info(cell: &ConsoleCell) -> CHAR_INFO {
    CHAR_INFO {
        Char: CHAR_INFO_0 {
            UnicodeChar: cell.unit,
        },
        Attributes: cell.attributes,
    }
}

/// Some whole rows of the program's screen, few enough for one call.
struct Part {
    first: usize,
    count: usize,
    size: COORD,
    region: SMALL_RECT,
}

fn parts(place: Place, rows: usize, columns: usize) -> Vec<Part> {
    let step = (MOST_CELLS / columns).max(1);
    (0..rows)
        .step_by(step)
        .map(|first| {
            let count = step.min(rows - first);
            let height = i16::try_from(count).unwrap_or(0);
            let top = place.top + i16::try_from(first).unwrap_or(0);
            Part {
                first,
                count,
                size: COORD {
                    X: place.columns,
                    Y: height,
                },
                region: SMALL_RECT {
                    Left: 0,
                    Top: top,
                    Right: place.columns - 1,
                    Bottom: top + height - 1,
                },
            }
        })
        .collect()
}

/// FAR's `Clear` (its own `cls`): the program's screen emptied, the scrollback left alone.
pub fn clear_console_screen() -> io::Result<()> {
    let place = place()?;
    let cells = u32::try_from(i32::from(place.columns) * i32::from(place.rows)).unwrap_or(0);
    let start = COORD { X: 0, Y: place.top };
    let mut written = 0u32;
    // SAFETY: plain values and a live local.
    checked(unsafe {
        FillConsoleOutputCharacterW(output(), u16::from(b' '), cells, start, &raw mut written)
    })?;
    // SAFETY: as above.
    checked(unsafe { FillConsoleOutputAttribute(output(), PLAIN, cells, start, &raw mut written) })
}

pub(super) fn output_mode() -> io::Result<u32> {
    let mut mode = 0u32;
    // SAFETY: `mode` is a live local; an invalid handle makes the call fail.
    checked(unsafe { GetConsoleMode(output(), &raw mut mode) })?;
    Ok(mode)
}

/// `text` written where the cursor stands, `\n` a new line.
pub fn write_console(text: &str) -> io::Result<()> {
    write(&text.replace('\n', "\r\n"))
}

fn write(text: &str) -> io::Result<()> {
    let units: Vec<u16> = text.encode_utf16().collect();
    for part in units.chunks(8192) {
        let mut written = 0u32;
        // SAFETY: `part` is alive for the call and its length is given.
        checked(unsafe {
            WriteConsoleW(
                output(),
                part.as_ptr(),
                u32::try_from(part.len()).unwrap_or(0),
                &raw mut written,
                null(),
            )
        })?;
    }
    Ok(())
}

/// Whether the console takes sequences: Windows 10 and later (FAR's `IsVtActive`).
pub fn takes_sequences() -> bool {
    output_mode().is_ok_and(|mode| mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0)
}

/// A sequence for the console, where it takes them: Windows 10 and later (FAR's `send_vt_command`).
/// Only what tells or looks, so a console that refuses it loses nothing.
pub fn send_sequence(sequence: &str) {
    if takes_sequences() {
        let _ = write(sequence);
    }
}

/// The console asked to keep a copy of the program's screen on a page of its own (FAR's
/// `stash_output`): its exact colours, which [`read_console_screen`] cannot tell. The classic console
/// knows no pages and copies within the one it has: the same place there and back leaves it as it is,
/// and the 16 colours are what is shown again. So the copy must never go to another place.
pub fn keep_exact_screen() {
    send_sequence(&format!("\x1b[;;;;1;;;{KEPT_PAGE}$v"));
}

/// The kept copy's cells back in their place (FAR's `unstash_output`): rows and columns from 0, both
/// ends in.
pub fn show_exact_cells(top: u16, left: u16, bottom: u16, right: u16) {
    send_sequence(&format!(
        "\x1b[{};{};{};{};{KEPT_PAGE};{};{};1$v",
        top + 1,
        left + 1,
        bottom + 1,
        right + 1,
        top + 1,
        left + 1
    ));
}

/// The colours what is written next has: a console's own.
pub fn set_plain_colours() {
    // SAFETY: plain values; only the look of what follows.
    unsafe { SetConsoleTextAttribute(output(), PLAIN) };
}

/// The console as the program needs it at its start (FAR's `InitConsole`): what it had is kept for the
/// commands and the end.
pub fn begin_console_output() -> io::Result<()> {
    open_console_output()?;
    let found = Initial {
        output: output_mode()?,
        cursor_size: super::console::console_cursor_size().unwrap_or(25),
    };
    if let Ok(mut initial) = INITIAL.lock() {
        initial.get_or_insert(found);
    }
    fit_buffer_width()?;
    set_program_output()
}

/// The buffer no wider than the window (FAR's `AdjustConsoleScreenBufferSize`, its `WindowMode.StickyX`):
/// the rows kept are the window's, whole.
fn fit_buffer_width() -> io::Result<()> {
    let info = info()?;
    let columns = info.srWindow.Right - info.srWindow.Left + 1;
    if info.dwSize.X == columns {
        return Ok(());
    }
    let size = COORD {
        X: columns,
        Y: info.dwSize.Y,
    };
    // SAFETY: plain values.
    checked(unsafe { SetConsoleScreenBufferSize(output(), size) })
}

/// The console after its window took another size (FAR's `ProcessBufferSizeEvent`): the buffer as wide
/// as it, and it at the buffer's end again, which a window made shorter leaves.
pub fn fit_to_window() -> io::Result<()> {
    fit_buffer_width()?;
    show_program_window().map(|_| ())
}

/// The output's mode as the program needs it (FAR's `SetFarConsoleMode`).
fn set_program_output() -> io::Result<()> {
    let initial = initial().map_or_else(output_mode, |initial| Ok(initial.output))?;
    let common = initial | ENABLE_PROCESSED_OUTPUT | ENABLE_WRAP_AT_EOL_OUTPUT;
    let sequences = common | ENABLE_VIRTUAL_TERMINAL_PROCESSING | ENABLE_LVB_GRID_WORLDWIDE;
    let plain = common & !ENABLE_VIRTUAL_TERMINAL_PROCESSING;
    let knows_colours = super::newer::system_build() >= FIRST_FULL_SEQUENCES;
    // SAFETY: plain values. A console before Windows 10 refuses the sequences' flag: without it then.
    checked(unsafe {
        i32::from(
            (knows_colours && SetConsoleMode(output(), sequences) != 0)
                || SetConsoleMode(output(), plain) != 0,
        )
    })
}

fn initial() -> Option<Initial> {
    INITIAL.lock().ok().and_then(|initial| *initial)
}

/// The console's output where the standard one is something else (FAR's `InitConsole`): a new console
/// after [`renew_console`], a start with its output given away.
fn open_console_output() -> io::Result<()> {
    if output_mode().is_ok() {
        return Ok(());
    }
    let name: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
    // SAFETY: `name` is NUL-terminated and outlives the call; null attributes and template are allowed.
    let opened = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if opened == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the open handle stays the process's standard output for the rest of the run.
    checked(unsafe { SetStdHandle(STD_OUTPUT_HANDLE, opened) })?;
    // SAFETY: as above.
    checked(unsafe { SetStdHandle(STD_ERROR_HANDLE, opened) })
}

/// The console as it was before the program, for a command (FAR's `external_execution_context`) or at
/// the end. Keys typed before are not the command's.
pub fn give_console() {
    send_sequence("\x1b[?1004l");
    if let Ok(handle) = input_handle() {
        // SAFETY: the open console input.
        unsafe { FlushConsoleInputBuffer(handle) };
    }
    give_console_input();
    let Some(initial) = initial() else {
        return;
    };
    let cursor = CONSOLE_CURSOR_INFO {
        dwSize: initial.cursor_size.clamp(1, 100),
        bVisible: 1,
    };
    // SAFETY: plain values and a live local; nothing to do about a console that refuses its own.
    unsafe {
        SetConsoleCursorInfo(output(), &raw const cursor);
        SetConsoleMode(output(), initial.output);
    }
}

/// The console back from a command, whatever modes it left and whatever it showed there (FAR's
/// `SetFarConsoleMode(true)`): a screen of its own may be held by what it left running.
pub fn take_console() -> io::Result<()> {
    // SAFETY: the program's own output; it stays as it was when the console refuses.
    unsafe { SetConsoleActiveScreenBuffer(output()) };
    take_console_input()?;
    set_program_output()?;
    send_sequence("\x1b[?1004h");
    Ok(())
}

/// Hides the cursor or shows it, its size as it is.
pub fn show_console_cursor(shown: bool) {
    let mut cursor = CONSOLE_CURSOR_INFO {
        dwSize: 0,
        bVisible: 0,
    };
    // SAFETY: a live local both ways; only the cursor's look.
    unsafe {
        if GetConsoleCursorInfo(output(), &raw mut cursor) != 0 {
            cursor.bVisible = i32::from(shown);
            SetConsoleCursorInfo(output(), &raw const cursor);
        }
    }
}

/// Room made on the program's screen: at least `wanted` empty rows at its bottom, scrolled in as FAR
/// does (`console_session::scroll`): new lines from the last row, so what goes up is kept in the
/// console's scrollback. Whether it scrolled.
pub fn make_room(wanted: u16) -> io::Result<bool> {
    let screen = read_console_screen()?;
    let free = screen.empty_rows_at_bottom(wanted);
    if free >= wanted {
        return Ok(false);
    }
    set_screen_cursor(0, screen.rows.saturating_sub(1))?;
    write_console(&"\n".repeat(usize::from(wanted - free)))?;
    Ok(true)
}

/// The console's window scrolled by `lines` over the whole buffer (FAR's `ScrollWindow`, Ctrl+Alt with
/// the arrows): negative towards what came before. Whether it moved.
pub fn scroll_console(lines: i32) -> io::Result<bool> {
    let info = info()?;
    let (top, bottom) = scrolled(info.dwSize.Y, info.srWindow, lines);
    if top == info.srWindow.Top {
        return Ok(false);
    }
    let window = SMALL_RECT {
        Top: top,
        Bottom: bottom,
        ..info.srWindow
    };
    // SAFETY: `window` is a live local; absolute cells of the buffer.
    checked(unsafe { SetConsoleWindowInfo(output(), 1, &raw const window) })?;
    Ok(true)
}

/// The window's top and bottom rows after a scroll by `lines`, inside a buffer of `height` rows.
fn scrolled(height: i16, window: SMALL_RECT, lines: i32) -> (i16, i16) {
    let rows = i32::from(window.Bottom - window.Top);
    let last = (i32::from(height) - 1 - rows).max(0);
    let top = i32::from(window.Top).saturating_add(lines).clamp(0, last);
    (
        i16::try_from(top).unwrap_or(0),
        i16::try_from(top + rows).unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(top: i16, bottom: i16) -> SMALL_RECT {
        SMALL_RECT {
            Left: 0,
            Top: top,
            Right: 99,
            Bottom: bottom,
        }
    }

    #[test]
    fn the_program_s_screen_is_the_buffer_s_last_rows() {
        let place = place_in(COORD { X: 120, Y: 9001 }, window(40, 69));
        assert_eq!((place.top, place.columns, place.rows), (8971, 100, 30));
        let whole = place_in(COORD { X: 100, Y: 30 }, window(0, 29));
        assert_eq!((whole.top, whole.rows), (0, 30), "no scrollback");
    }

    #[test]
    fn the_window_scrolls_inside_the_buffer_only() {
        assert_eq!(scrolled(300, window(270, 299), -1), (269, 298));
        assert_eq!(scrolled(300, window(270, 299), 1), (270, 299));
        assert_eq!(scrolled(300, window(10, 39), -500), (0, 29));
        assert_eq!(scrolled(300, window(10, 39), i32::MAX), (270, 299));
        assert_eq!(scrolled(30, window(0, 29), -5), (0, 29), "no scrollback");
    }

    #[test]
    fn a_big_screen_goes_in_parts_no_call_refuses() {
        let place = Place {
            top: 100,
            columns: 500,
            rows: 120,
        };
        let parts = parts(place, 120, 500);
        assert!(parts.iter().all(|part| part.count * 500 <= MOST_CELLS));
        assert_eq!(parts.iter().map(|part| part.count).sum::<usize>(), 120);
        assert_eq!(parts[0].region.Top, 100);
        assert_eq!(parts.last().unwrap().region.Bottom, 219);
    }
}
