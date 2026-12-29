//! Alt+F9 (FAR's `SetVideoMode`, `ChangeVideoMode` in `interf.cpp`): the console's window maximized,
//! its screen as large as the display takes (`GetLargestConsoleWindowSize`), or back to the size it had
//! before. Windows Terminal's tab: its window maximized or restored, the terminal sizing the console
//! itself (FAR's message goes to the terminal's hidden console window and does nothing there).

use std::sync::Mutex;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::System::Console::{
    CONSOLE_FONT_INFOEX, CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleScreenBufferInfo,
    GetConsoleWindow, GetCurrentConsoleFontEx, GetLargestConsoleWindowSize, GetStdHandle,
    SMALL_RECT, STD_OUTPUT_HANDLE, SetConsoleScreenBufferSize, SetConsoleWindowInfo,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOTOWNER, GetAncestor, GetClientRect, GetSystemMetrics, IsWindowVisible, IsZoomed,
    SC_MAXIMIZE, SC_RESTORE, SM_CXVSCROLL, SW_MAXIMIZE, SW_RESTORE, SendMessageW, ShowWindow,
    WM_SYSCOMMAND,
};

/// The console's size before Alt+F9 maximized it (FAR's `NonMaximisedBufferSize`).
static RESTORED: Mutex<Option<(i16, i16)>> = Mutex::new(None);

/// Alt+F9: the console's window maximized, or back to its size before.
pub fn toggle_console_maximized() {
    // SAFETY: GetConsoleWindow takes no arguments.
    let console = unsafe { GetConsoleWindow() };
    if console.is_null() {
        return;
    }
    if super::console::shown_by_windows_terminal() == Some(true) {
        // SAFETY: a window handle the system gave; the calls fail on one that is gone.
        unsafe {
            let terminal = GetAncestor(console, GA_ROOTOWNER);
            let shown = if IsZoomed(terminal) != 0 {
                SW_RESTORE
            } else {
                SW_MAXIMIZE
            };
            ShowWindow(terminal, shown);
        }
        return;
    }
    // A pseudo console's hidden window (another terminal's): nothing to maximize.
    // SAFETY: the console's window, as above.
    if unsafe { IsWindowVisible(console) } == 0 {
        return;
    }
    // SAFETY: as above.
    let zoomed = unsafe { IsZoomed(console) } != 0;
    let restored = RESTORED.lock().map(|kept| *kept).unwrap_or(None);
    if zoomed {
        // SAFETY: the console's window; the message is the system menu's Restore.
        unsafe { SendMessageW(console, WM_SYSCOMMAND, SC_RESTORE as usize, 0) };
        if let Some(size) = restored {
            set_screen_size(size);
        }
        return;
    }
    if let Some((_, window)) = screen()
        && let Ok(mut kept) = RESTORED.lock()
    {
        *kept = Some(size_of(&window));
    }
    // SAFETY: the console's window; the message is the system menu's Maximize.
    unsafe { SendMessageW(console, WM_SYSCOMMAND, SC_MAXIMIZE as usize, 0) };
    if !super::user_console::takes_sequences() {
        // Before Windows 10 it grows no wider than its buffer: the largest size (FAR), less the scroll
        // bar's columns. Its client area follows later: nothing to fit to yet.
        if let Some(size) = largest_beside_scroll_bar() {
            set_screen_size(size);
        }
        return;
    }
    // The cells the maximized window shows, not the largest size alone: that one counts no scroll bar,
    // and the scroll back's vertical one took three columns, which then scrolled sideways (the owner's
    // after alpha.10). Once more after the first: a scroll bar shown or hidden changes the room.
    for _ in 0..2 {
        if let Some(size) = fitted(console)
            && screen().is_some_and(|(_, window)| size_of(&window) != size)
        {
            set_screen_size(size);
        }
    }
}

/// The largest window the display takes, with room for the vertical scroll bar.
fn largest_beside_scroll_bar() -> Option<(i16, i16)> {
    // SAFETY: the standard output's handle; a failure gives 0 x 0.
    let largest = unsafe { GetLargestConsoleWindowSize(GetStdHandle(STD_OUTPUT_HANDLE)) };
    let (cell, _) = super::picture_window::font_cell()?;
    // SAFETY: a plain value.
    let bar = u16::try_from(unsafe { GetSystemMetrics(SM_CXVSCROLL) }).ok()?;
    let bar = i16::try_from(bar.div_ceil(cell)).ok()?;
    (largest.X > bar && largest.Y > 0).then_some((largest.X - bar, largest.Y))
}

/// The columns and rows the console's window shows whole: its client area by the font's cell, at most
/// the largest size the console takes.
fn fitted(console: HWND) -> Option<(i16, i16)> {
    // SAFETY: the standard output's handle.
    let output = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    // SAFETY: the handle; a failure gives 0 x 0.
    let largest = unsafe { GetLargestConsoleWindowSize(output) };
    // SAFETY: plain structures the calls fill.
    let mut client: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: as above.
    let mut font: CONSOLE_FONT_INFOEX = unsafe { std::mem::zeroed() };
    font.cbSize = u32::try_from(std::mem::size_of::<CONSOLE_FONT_INFOEX>()).unwrap_or(0);
    // SAFETY: the console's window, the handle and room for the answers.
    let read = unsafe {
        GetClientRect(console, &raw mut client) != 0
            && GetCurrentConsoleFontEx(output, 0, &raw mut font) != 0
    };
    let client = read.then_some((client.right - client.left, client.bottom - client.top));
    cells_shown(
        client,
        (font.dwFontSize.X, font.dwFontSize.Y),
        (largest.X, largest.Y),
    )
}

/// The whole cells of `cell` pixels in a `client` area of pixels, at most `largest`; the largest when
/// the window or the font cannot be read; none when the largest is unknown too.
fn cells_shown(
    client: Option<(i32, i32)>,
    cell: (i16, i16),
    largest: (i16, i16),
) -> Option<(i16, i16)> {
    if largest.0 <= 0 || largest.1 <= 0 {
        return None;
    }
    let Some((width, height)) = client.filter(|_| cell.0 > 0 && cell.1 > 0) else {
        return Some(largest);
    };
    let cells = |pixels: i32, cell: i16, most: i16| {
        i16::try_from(pixels / i32::from(cell))
            .unwrap_or(most)
            .clamp(1, most)
    };
    Some((
        cells(width, cell.0, largest.0),
        cells(height, cell.1, largest.1),
    ))
}

/// The console's buffer size and its window, as it shows them now.
fn screen() -> Option<(COORD, SMALL_RECT)> {
    // SAFETY: a plain structure the call fills.
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: the standard output's handle and room for the answer.
    let read =
        unsafe { GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &raw mut info) };
    (read != 0).then_some((info.dwSize, info.srWindow))
}

/// A window's columns and rows.
fn size_of(window: &SMALL_RECT) -> (i16, i16) {
    (
        window.Right.saturating_sub(window.Left).saturating_add(1),
        window.Bottom.saturating_sub(window.Top).saturating_add(1),
    )
}

/// The console's window `columns` x `rows` (FAR's `ChangeVideoMode`): the buffer grown first where it
/// is smaller, its width then made the window's (no horizontal scroll bar); its rows above kept.
fn set_screen_size((columns, rows): (i16, i16)) {
    let Some((buffer, window)) = screen() else {
        return;
    };
    // SAFETY: the standard output's handle.
    let output = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    let grown = COORD {
        X: buffer.X.max(columns),
        Y: buffer.Y.max(rows),
    };
    if grown.X != buffer.X || grown.Y != buffer.Y {
        // SAFETY: the handle and a size by value.
        unsafe { SetConsoleScreenBufferSize(output, grown) };
    }
    let top = window.Top.min(grown.Y.saturating_sub(rows)).max(0);
    let shown = SMALL_RECT {
        Left: 0,
        Top: top,
        Right: columns - 1,
        Bottom: top.saturating_add(rows - 1),
    };
    // SAFETY: the handle and the rectangle, alive through the call.
    unsafe { SetConsoleWindowInfo(output, 1, &raw const shown) };
    if grown.X != columns {
        let narrowed = COORD {
            X: columns,
            Y: grown.Y,
        };
        // SAFETY: as above.
        unsafe { SetConsoleScreenBufferSize(output, narrowed) };
    }
}

#[cfg(test)]
mod tests {
    use super::cells_shown;

    /// The owner's after alpha.10: a maximized window of 1903 x 1009 pixels in 8 x 16 cells shows 237
    /// columns, not the 240 of the largest size (the vertical scroll bar's room).
    #[test]
    fn the_cells_shown_are_the_client_areas_whole_cells() {
        assert_eq!(
            cells_shown(Some((1903, 1009)), (8, 16), (240, 63)),
            Some((237, 63))
        );
        assert_eq!(
            cells_shown(Some((5000, 5000)), (8, 16), (240, 63)),
            Some((240, 63)),
            "never past the largest"
        );
        assert_eq!(cells_shown(Some((3, 3)), (8, 16), (240, 63)), Some((1, 1)));
        assert_eq!(cells_shown(None, (8, 16), (240, 63)), Some((240, 63)));
        assert_eq!(
            cells_shown(Some((1903, 1009)), (0, 16), (240, 63)),
            Some((240, 63))
        );
        assert_eq!(cells_shown(Some((1903, 1009)), (8, 16), (0, 63)), None);
        assert_eq!(cells_shown(Some((1903, 1009)), (8, 16), (240, 0)), None);
    }
}
