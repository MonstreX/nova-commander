//! The keys waiting in the console for a running command, and a key waited for while the program shows a
//! list on the user screen.

use std::io;

use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::System::Console::{
    GetNumberOfConsoleInputEvents, INPUT_RECORD, PeekConsoleInputW, ReadConsoleInputW,
};
use windows_sys::Win32::System::Threading::WaitForSingleObject;

use super::console_input::{convert, input_handle};
use super::user_console::checked;
use crate::platform::input::{ConsoleRecord, KeyRecord, key};

/// Whether `wanted` is among the keys waiting for the running command, which stay there for it (FAR's
/// `input_queue_inspector`).
pub(super) fn is_key_waiting(wanted: fn(KeyRecord) -> bool) -> bool {
    let Ok(handle) = input_handle() else {
        return false;
    };
    let mut waiting = 0u32;
    // SAFETY: the open console input; `waiting` is a live local.
    let told = unsafe {
        WaitForSingleObject(handle, 0) == WAIT_OBJECT_0
            && GetNumberOfConsoleInputEvents(handle, &raw mut waiting) != 0
    };
    if !told || waiting == 0 {
        return false;
    }
    let room = usize::try_from(waiting).unwrap_or(1).min(1024);
    // SAFETY: an all-zero INPUT_RECORD is a valid value of this plain C struct.
    let mut records: Vec<INPUT_RECORD> = vec![unsafe { std::mem::zeroed() }; room];
    let mut count = 0u32;
    // SAFETY: `records` holds `room` records; `count` is a live local.
    let peeked = unsafe {
        PeekConsoleInputW(
            handle,
            records.as_mut_ptr(),
            u32::try_from(room).unwrap_or(1),
            &raw mut count,
        )
    } != 0;
    peeked
        && records
            .iter()
            .take(usize::try_from(count).unwrap_or(0))
            .any(|record| matches!(convert(record), ConsoleRecord::Key(key) if wanted(key)))
}

/// The next key pressed, waited for; a held Ctrl, Shift or Alt alone is none.
pub fn wait_console_key() -> io::Result<KeyRecord> {
    let handle = input_handle()?;
    loop {
        // SAFETY: an all-zero INPUT_RECORD is a valid value of this plain C struct.
        let mut record: INPUT_RECORD = unsafe { std::mem::zeroed() };
        let mut count = 0u32;
        // SAFETY: the open console input; both are live locals, the room for one record.
        checked(unsafe { ReadConsoleInputW(handle, &raw mut record, 1, &raw mut count) })?;
        if let ConsoleRecord::Key(pressed) = convert(&record)
            && count > 0
            && pressed.down
            && !is_held_alone(pressed.virtual_key)
        {
            return Ok(pressed);
        }
    }
}

/// Shift, Ctrl, Alt, the locks and the Windows keys.
fn is_held_alone(virtual_key: u16) -> bool {
    const SHIFT: u16 = 0x10;
    const CAPS_LOCK: u16 = 0x14;
    const LEFT_WINDOWS: u16 = 0x5B;
    const RIGHT_WINDOWS: u16 = 0x5C;
    const NUM_LOCK: u16 = 0x90;
    const SCROLL_LOCK: u16 = 0x91;
    (SHIFT..=key::MENU).contains(&virtual_key)
        || [
            CAPS_LOCK,
            LEFT_WINDOWS,
            RIGHT_WINDOWS,
            NUM_LOCK,
            SCROLL_LOCK,
        ]
        .contains(&virtual_key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_modifier_alone_is_no_key() {
        for held in [0x10, 0x11, 0x12, 0x14, 0x5B, 0x90] {
            assert!(is_held_alone(held), "{held:#x}");
        }
        for pressed in [key::ESCAPE, key::RETURN, key::NEXT, 0x20, 0x43] {
            assert!(!is_held_alone(pressed), "{pressed:#x}");
        }
    }
}
