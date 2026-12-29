//! The console's input as FAR reads it: its records one by one (`ReadConsoleInputW`), under the input
//! mode of FAR's `interf.cpp`.

use std::ffi::c_void;
use std::io;
use std::ptr::null;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{
    DOUBLE_CLICK, ENABLE_ECHO_INPUT, ENABLE_EXTENDED_FLAGS, ENABLE_LINE_INPUT, ENABLE_MOUSE_INPUT,
    ENABLE_PROCESSED_INPUT, ENABLE_QUICK_EDIT_MODE, ENABLE_VIRTUAL_TERMINAL_INPUT,
    ENABLE_WINDOW_INPUT, FOCUS_EVENT, FROM_LEFT_1ST_BUTTON_PRESSED, FROM_LEFT_2ND_BUTTON_PRESSED,
    GetConsoleMode, INPUT_RECORD, KEY_EVENT, LEFT_ALT_PRESSED, LEFT_CTRL_PRESSED, MOUSE_EVENT,
    MOUSE_EVENT_RECORD, MOUSE_HWHEELED, MOUSE_MOVED, MOUSE_WHEELED, RIGHT_ALT_PRESSED,
    RIGHT_CTRL_PRESSED, RIGHTMOST_BUTTON_PRESSED, ReadConsoleInputW, SHIFT_PRESSED, SetConsoleMode,
    WINDOW_BUFFER_SIZE_EVENT,
};
use windows_sys::Win32::System::Threading::WaitForSingleObject;

use super::user_console::{info, is_program_window_shown, screen_top};
use crate::platform::input::{
    ConsoleRecord, ControlKeys, KeyRecord, MouseButtons, MouseKind, MouseRecord, TerminalAnswers,
};

/// The program reads the console itself here.
pub const READS_CONSOLE: bool = true;

/// No mode is saved in [`SAVED_MODE`].
const NOT_SAVED: u64 = u64::MAX;
/// The mode the console's input had before the program's: an atomic, the panic hook reads it too.
static SAVED_MODE: AtomicU64 = AtomicU64::new(NOT_SAVED);

/// The buffer's columns and rows, then the window's, as last seen.
type Sizes = [i16; 4];
static SIZES: Mutex<Option<Sizes>> = Mutex::new(None);

/// Whether the program takes the mouse now.
static MOUSE: AtomicBool = AtomicBool::new(false);
/// The open `CONIN$`; 0 before the first use and after [`forget_input_handle`].
static OPENED: AtomicUsize = AtomicUsize::new(0);

/// `CONIN$`, whatever the standard input was redirected to; open as long as the console is the
/// program's.
pub(super) fn input_handle() -> io::Result<HANDLE> {
    let known = OPENED.load(Ordering::SeqCst);
    if known != 0 {
        return Ok(known as *mut c_void);
    }
    let name: Vec<u16> = "CONIN$\0".encode_utf16().collect();
    // SAFETY: `name` is NUL-terminated and outlives the call; the null security attributes and
    // template are allowed.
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
        return Err(io::Error::other("the console's input cannot be opened"));
    }
    match OPENED.compare_exchange(0, opened as usize, Ordering::SeqCst, Ordering::SeqCst) {
        Ok(_) => Ok(opened),
        Err(other) => {
            // Another thread opened it meanwhile: one is enough.
            // SAFETY: the handle opened above, used nowhere.
            unsafe { CloseHandle(opened) };
            Ok(other as *mut c_void)
        }
    }
}

/// The console was changed for a new one: its input is opened anew, its mode is another's.
pub(super) fn forget_input_handle() {
    SAVED_MODE.store(NOT_SAVED, Ordering::SeqCst);
    let old = OPENED.swap(0, Ordering::SeqCst);
    if old != 0 {
        // SAFETY: the handle was this module's, and no other keeps it.
        unsafe { CloseHandle(old as *mut c_void) };
    }
}

/// FAR's `SetFarConsoleMode`: resizes are reported, the keys come as they are; with the mouse its
/// records come and the console's own selection (Quick Edit) is off, but while the user looks at what
/// is above the program's screen (`scrolled`).
const fn program_mode(mode: u32, mouse: bool, scrolled: bool) -> u32 {
    let mode = (mode | ENABLE_WINDOW_INPUT)
        & !(ENABLE_PROCESSED_INPUT
            | ENABLE_LINE_INPUT
            | ENABLE_ECHO_INPUT
            | ENABLE_VIRTUAL_TERMINAL_INPUT
            | ENABLE_MOUSE_INPUT);
    let mode = if mouse {
        (mode | ENABLE_MOUSE_INPUT | ENABLE_EXTENDED_FLAGS) & !ENABLE_QUICK_EDIT_MODE
    } else {
        mode
    };
    if scrolled {
        mode | ENABLE_EXTENDED_FLAGS | ENABLE_QUICK_EDIT_MODE
    } else {
        mode
    }
}

/// The program's mode set unless it is there (FAR does so before every wait: what still runs in the
/// console may change it, and the user may scroll).
fn keep_program_mode(handle: HANDLE) -> io::Result<()> {
    let mut mode = 0u32;
    // SAFETY: `handle` is the open console input and `mode` a live local.
    if unsafe { GetConsoleMode(handle, &mut mode) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let wanted = program_mode(
        mode,
        MOUSE.load(Ordering::SeqCst),
        !is_program_window_shown(),
    );
    // SAFETY: `handle` is the open console input.
    if wanted != mode && unsafe { SetConsoleMode(handle, wanted) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Saves the console's input mode and sets the program's.
pub fn begin_console_input(mouse: bool) -> io::Result<()> {
    let handle = input_handle()?;
    let mut mode = 0u32;
    // SAFETY: `handle` is the open console input and `mode` a live local.
    if unsafe { GetConsoleMode(handle, &mut mode) } == 0 {
        return Err(io::Error::last_os_error());
    }
    SAVED_MODE.store(u64::from(mode), Ordering::SeqCst);
    is_resized();
    set_console_mouse(mouse)
}

/// The mouse on or off, as Options > Interface says (FAR's `SetFarConsoleMode`).
pub fn set_console_mouse(mouse: bool) -> io::Result<()> {
    MOUSE.store(mouse, Ordering::SeqCst);
    keep_program_mode(input_handle()?)
}

/// What the terminal told of itself: nothing, the program asks nothing here (U12b; the environment
/// tells the graphics, `ui::graphics`).
pub fn terminal_answers() -> TerminalAnswers {
    TerminalAnswers::default()
}

/// The mode [`begin_console_input`] found, back; nothing when none is saved. Called on every way out,
/// the panic hook too, so it never fails and never panics.
pub fn end_console_input() {
    let Ok(mode) = u32::try_from(SAVED_MODE.swap(NOT_SAVED, Ordering::SeqCst)) else {
        return;
    };
    if let Ok(handle) = input_handle() {
        // SAFETY: `handle` is the open console input. A failure leaves what can only be left.
        unsafe { SetConsoleMode(handle, mode) };
    }
}

/// The console's own input mode back for a command; the program's comes with [`take_console_input`].
pub(super) fn give_console_input() {
    let Ok(mode) = u32::try_from(SAVED_MODE.load(Ordering::SeqCst)) else {
        return;
    };
    if let Ok(handle) = input_handle() {
        // SAFETY: `handle` is the open console input; nothing to do about one that refuses its mode.
        unsafe { SetConsoleMode(handle, mode) };
    }
}

/// Whether the buffer or the window took another size since the last call. Windows 10's console sends its
/// record of one for a window only scrolled too, which must stay where the user put it (FAR skips
/// those).
fn is_resized() -> bool {
    let Ok(info) = info() else {
        return true;
    };
    let window = info.srWindow;
    let sizes = [
        info.dwSize.X,
        info.dwSize.Y,
        window.Right - window.Left,
        window.Bottom - window.Top,
    ];
    let mut seen = SIZES.lock().unwrap_or_else(PoisonError::into_inner);
    seen.replace(sizes) != Some(sizes)
}

/// The program's input mode after a command, or in a new console.
pub(super) fn take_console_input() -> io::Result<()> {
    // Noted: the size itself is looked at after a command.
    is_resized();
    let mouse = MOUSE.load(Ordering::SeqCst);
    match SAVED_MODE.load(Ordering::SeqCst) {
        NOT_SAVED => begin_console_input(mouse),
        _ => set_console_mouse(mouse),
    }
}

/// The next record; `None` when none came within `wait`.
pub fn read_console(wait: Duration) -> io::Result<Option<ConsoleRecord>> {
    let handle = input_handle()?;
    // Once for all that is queued.
    if !wait.is_zero() && SAVED_MODE.load(Ordering::SeqCst) != NOT_SAVED {
        // Refused, the console is going: the wait tells.
        let _ = keep_program_mode(handle);
    }
    let millis = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX - 1);
    // SAFETY: `handle` is the open console input, which stays open.
    match unsafe { WaitForSingleObject(handle, millis) } {
        WAIT_OBJECT_0 => {}
        WAIT_TIMEOUT => return Ok(None),
        _ => return Err(io::Error::last_os_error()),
    }
    // SAFETY: an all-zero INPUT_RECORD is a valid value of this plain C struct.
    let mut record: INPUT_RECORD = unsafe { std::mem::zeroed() };
    let mut count = 0u32;
    // SAFETY: the buffer is one live record, as the length says; `count` is a live local.
    if unsafe { ReadConsoleInputW(handle, &mut record, 1, &mut count) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((count > 0).then(|| match convert(&record) {
        ConsoleRecord::Resized if !is_resized() => ConsoleRecord::Other,
        record => record,
    }))
}

pub(super) fn convert(record: &INPUT_RECORD) -> ConsoleRecord {
    match u32::from(record.EventType) {
        KEY_EVENT => {
            // SAFETY: `EventType` says the union holds a key event.
            let key = unsafe { record.Event.KeyEvent };
            ConsoleRecord::Key(KeyRecord {
                down: key.bKeyDown != 0,
                virtual_key: key.wVirtualKeyCode,
                // SAFETY: both union members are the same 16 bits, any value is valid.
                unit: unsafe { key.uChar.UnicodeChar },
                control: control_keys(key.dwControlKeyState),
            })
        }
        MOUSE_EVENT => {
            // SAFETY: `EventType` says the union holds a mouse event.
            let mouse = unsafe { record.Event.MouseEvent };
            mouse_record(&mouse, screen_top()).map_or(ConsoleRecord::Other, ConsoleRecord::Mouse)
        }
        WINDOW_BUFFER_SIZE_EVENT => ConsoleRecord::Resized,
        // SAFETY: `EventType` says the union holds a focus event.
        FOCUS_EVENT => ConsoleRecord::Focus(unsafe { record.Event.FocusEvent.bSetFocus } != 0),
        _ => ConsoleRecord::Other,
    }
}

/// The mouse on the program's screen, which begins at the buffer's row `top`; `None` above it, where
/// nothing is the program's.
fn mouse_record(mouse: &MOUSE_EVENT_RECORD, top: i16) -> Option<MouseRecord> {
    let state = mouse.dwButtonState;
    // The wheel's distance is the high word, signed.
    let [low, high] = (state >> 16).to_le_bytes()[..2] else {
        unreachable!()
    };
    let delta = i16::from_le_bytes([low, high]);
    let kind = match mouse.dwEventFlags {
        DOUBLE_CLICK => MouseKind::DoubleClick,
        MOUSE_MOVED => MouseKind::Moved,
        MOUSE_WHEELED => MouseKind::Wheel(delta),
        MOUSE_HWHEELED => MouseKind::HorizontalWheel(delta),
        _ => MouseKind::Button,
    };
    let row = i32::from(mouse.dwMousePosition.Y) - i32::from(top);
    Some(MouseRecord {
        column: u16::try_from(mouse.dwMousePosition.X).unwrap_or(0),
        row: u16::try_from(row).ok()?,
        buttons: MouseButtons {
            left: state & FROM_LEFT_1ST_BUTTON_PRESSED != 0,
            right: state & RIGHTMOST_BUTTON_PRESSED != 0,
            middle: state & FROM_LEFT_2ND_BUTTON_PRESSED != 0,
        },
        control: control_keys(mouse.dwControlKeyState),
        kind,
    })
}

fn control_keys(state: u32) -> ControlKeys {
    let on = |flag: u32| state & flag != 0;
    ControlKeys {
        shift: on(SHIFT_PRESSED),
        left_ctrl: on(LEFT_CTRL_PRESSED),
        right_ctrl: on(RIGHT_CTRL_PRESSED),
        left_alt: on(LEFT_ALT_PRESSED),
        right_alt: on(RIGHT_ALT_PRESSED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_mode_reports_resizes_and_takes_the_keys_raw() {
        let cooked = ENABLE_PROCESSED_INPUT
            | ENABLE_LINE_INPUT
            | ENABLE_ECHO_INPUT
            | ENABLE_VIRTUAL_TERMINAL_INPUT
            | ENABLE_MOUSE_INPUT;
        assert_eq!(program_mode(cooked, false, false), ENABLE_WINDOW_INPUT);
    }

    #[test]
    fn with_the_mouse_its_records_come_and_quick_edit_is_off() {
        let mode = program_mode(ENABLE_QUICK_EDIT_MODE | ENABLE_EXTENDED_FLAGS, true, false);
        assert_eq!(mode & ENABLE_MOUSE_INPUT, ENABLE_MOUSE_INPUT);
        assert_eq!(mode & ENABLE_QUICK_EDIT_MODE, 0);
        assert_eq!(mode & ENABLE_EXTENDED_FLAGS, ENABLE_EXTENDED_FLAGS);
        let off = program_mode(ENABLE_MOUSE_INPUT | ENABLE_QUICK_EDIT_MODE, false, false);
        assert_eq!(off & ENABLE_MOUSE_INPUT, 0, "FAR's mouse off");
    }

    #[test]
    fn the_program_mode_leaves_other_flags_alone() {
        let quick_edit = 0x40;
        assert_eq!(
            program_mode(quick_edit, false, false) & quick_edit,
            quick_edit,
            "Quick Edit stays without the mouse"
        );
    }

    #[test]
    fn what_is_above_the_program_s_screen_is_the_user_s_to_select() {
        for mouse in [false, true] {
            let selecting = ENABLE_EXTENDED_FLAGS | ENABLE_QUICK_EDIT_MODE;
            assert_eq!(program_mode(0, mouse, true) & selecting, selecting);
        }
    }

    #[test]
    fn the_mouse_above_the_program_s_screen_is_not_the_program_s() {
        let at = |y: i16| {
            let mut mouse = MOUSE_EVENT_RECORD::default();
            mouse.dwMousePosition.X = 3;
            mouse.dwMousePosition.Y = y;
            mouse_record(&mouse, 270).map(|mouse| (mouse.column, mouse.row))
        };
        assert_eq!(at(272), Some((3, 2)));
        assert_eq!(at(270), Some((3, 0)));
        assert_eq!(at(269), None);
    }

    #[test]
    fn control_keys_tell_left_from_right() {
        let keys = control_keys(LEFT_CTRL_PRESSED | RIGHT_ALT_PRESSED);
        assert!(keys.left_ctrl && keys.right_alt);
        assert!(!keys.right_ctrl && !keys.left_alt && !keys.shift);
    }

    #[test]
    fn ending_with_nothing_saved_leaves_the_console_alone() {
        SAVED_MODE.store(NOT_SAVED, Ordering::SeqCst);
        end_console_input();
        assert_eq!(SAVED_MODE.load(Ordering::SeqCst), NOT_SAVED);
    }
}
