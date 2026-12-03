//! Alt+F9 (FAR's `SetVideoMode`, `ChangeVideoMode` in `interf.cpp`): the console's window maximized,
//! its screen as large as the display takes (`GetLargestConsoleWindowSize`), or back to the size it had
//! before. Windows Terminal's tab: its window maximized or restored, the terminal sizing the console
//! itself (FAR's message goes to the terminal's hidden console window and does nothing there).

use std::sync::Mutex;

use windows_sys::Win32::System::Console::{
    CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleScreenBufferInfo, GetConsoleWindow,
    GetLargestConsoleWindowSize, GetStdHandle, SMALL_RECT, STD_OUTPUT_HANDLE,
    SetConsoleScreenBufferSize, SetConsoleWindowInfo,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOTOWNER, GetAncestor, IsWindowVisible, IsZoomed, SC_MAXIMIZE, SC_RESTORE, SW_MAXIMIZE,
    SW_RESTORE, SendMessageW, ShowWindow, WM_SYSCOMMAND,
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
    // SAFETY: the standard output's handle; a failure gives 0 x 0.
    let largest = unsafe { GetLargestConsoleWindowSize(GetStdHandle(STD_OUTPUT_HANDLE)) };
    if largest.X > 0 && largest.Y > 0 {
        set_screen_size((largest.X, largest.Y));
    }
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
