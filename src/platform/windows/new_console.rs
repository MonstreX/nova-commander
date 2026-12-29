//! A new console for the program (FAR's `detach`): the old one is left to the command that runs in it, or
//! went down with one.

use std::io;
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Console::{
    AllocConsole, COORD, FlushConsoleInputBuffer, FreeConsole, GetConsoleWindow, SMALL_RECT,
    SetConsoleScreenBufferSize, SetConsoleWindowInfo,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsWindowVisible, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETHOTKEY,
};

use super::console::{shown_by_windows_terminal, survive_ctrl_break};
use super::console_alias::{all_aliases, set_aliases};
use super::console_input::{forget_input_handle, input_handle};
use super::user_console::{
    Place, begin_console_output, checked, forget_initial, info, output, place, show_program_window,
    take_console,
};

/// How long a new console's window is waited for.
const WINDOW_COMES: Duration = Duration::from_secs(1);

/// Whether nobody is at the console's other end any more (`ERROR_PIPE_NOT_CONNECTED`): a command took its
/// host down.
pub fn is_console_lost() -> bool {
    const PIPE_NOT_CONNECTED: i32 = 233;
    info().is_err_and(|error| error.raw_os_error() == Some(PIPE_NOT_CONNECTED))
}

/// The console left to the running command, a new one of the same size for the program (FAR's
/// `detach`).
pub fn renew_console() -> io::Result<()> {
    let size = place().ok();
    let aliases = all_aliases();
    leave_console();
    // SAFETY: no arguments.
    checked(unsafe { AllocConsole() })?;
    // The system forgets a process's handlers with its console.
    survive_ctrl_break();
    forget_input_handle();
    forget_initial();
    begin_console_output()?;
    take_console()?;
    if let Some(size) = size {
        // A terminal that sizes its consoles itself keeps its own.
        let _ = resize_console(size);
    }
    set_aliases(&aliases);
    show_program_window()?;
    wait_for_its_window();
    Ok(())
}

/// A new console's window shows itself, or Windows Terminal says a moment later that it shows it: the way
/// pictures are drawn is chosen by that, so it is waited for, no longer than [`WINDOW_COMES`].
fn wait_for_its_window() {
    let until = Instant::now() + WINDOW_COMES;
    // SAFETY: no arguments; a window that is gone makes the second call fail.
    while unsafe { IsWindowVisible(GetConsoleWindow()) } == 0
        && shown_by_windows_terminal() != Some(true)
        && Instant::now() < until
    {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The keys waiting there, the detach key among them, are not the command's (FAR's `detach`). Its
/// shortcut's hotkey must not bring up the console left (FAR); a window that does not answer keeps it.
fn leave_console() {
    if let Ok(input) = input_handle() {
        // SAFETY: the open console input; one that is gone refuses.
        unsafe { FlushConsoleInputBuffer(input) };
    }
    // SAFETY: no arguments; none without a console.
    let window = unsafe { GetConsoleWindow() };
    if !window.is_null() {
        let mut answer = 0usize;
        // SAFETY: the console's own window; `answer` is a live local.
        unsafe {
            SendMessageTimeoutW(
                window,
                WM_SETHOTKEY,
                0,
                0,
                SMTO_ABORTIFHUNG,
                1000,
                &raw mut answer,
            )
        };
    }
    // SAFETY: no arguments; fails without a console, which is what is wanted.
    unsafe { FreeConsole() };
}

/// The console's window made as `wanted` (FAR's `SetSize`), its buffer no smaller.
fn resize_console(wanted: Place) -> io::Result<()> {
    let buffer = info()?.dwSize;
    let size = COORD {
        X: buffer.X.max(wanted.columns),
        Y: buffer.Y.max(wanted.rows),
    };
    if (size.X, size.Y) != (buffer.X, buffer.Y) {
        // SAFETY: plain values.
        checked(unsafe { SetConsoleScreenBufferSize(output(), size) })?;
    }
    let window = SMALL_RECT {
        Left: 0,
        Top: size.Y - wanted.rows,
        Right: wanted.columns - 1,
        Bottom: size.Y - 1,
    };
    // SAFETY: `window` is a live local; absolute cells of the buffer.
    checked(unsafe { SetConsoleWindowInfo(output(), 1, &raw const window) })
}
