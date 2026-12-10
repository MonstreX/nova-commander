//! The other way round (ADR-0039): a key or a click of the program's own window over the monitor as
//! the bytes xterm sends for it, so the terminal's reader parses them with the rest ([`super::Parser`]).
//! The keys with their modifiers in CSI's `1;m` form, the mouse in SGR's.

/// A key of the window, by what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowKey {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    /// F1..F12.
    F(u8),
    Enter,
    Escape,
    Tab,
    Backspace,
    /// What the key types in the layout.
    Text(String),
}

/// The modifiers held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Held {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl Held {
    /// xterm's modifier parameter: 1 plus Shift 1, Alt 2, Ctrl 4.
    fn parameter(self) -> u8 {
        1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.ctrl)
    }

    fn any(self) -> bool {
        self.shift || self.ctrl || self.alt
    }
}

/// A mouse button of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowButton {
    Left,
    Middle,
    Right,
}

/// What the mouse did over the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowMouse {
    Press(WindowButton),
    Release(WindowButton),
    /// Notches, away from the user positive.
    Wheel(i32),
}

/// The bytes xterm sends for `key` with `held`.
pub fn key_bytes(key: &WindowKey, held: Held) -> Vec<u8> {
    let parameter = held.parameter();
    let csi_letter = |letter: char| {
        if held.any() {
            format!("\x1b[1;{parameter}{letter}")
        } else {
            format!("\x1b[{letter}")
        }
    };
    let tilde = |number: u8| {
        if held.any() {
            format!("\x1b[{number};{parameter}~")
        } else {
            format!("\x1b[{number}~")
        }
    };
    let text = match key {
        WindowKey::Up => csi_letter('A'),
        WindowKey::Down => csi_letter('B'),
        WindowKey::Right => csi_letter('C'),
        WindowKey::Left => csi_letter('D'),
        WindowKey::Home => csi_letter('H'),
        WindowKey::End => csi_letter('F'),
        WindowKey::Insert => tilde(2),
        WindowKey::Delete => tilde(3),
        WindowKey::PageUp => tilde(5),
        WindowKey::PageDown => tilde(6),
        WindowKey::F(number @ 1..=4) => {
            let letter = char::from(b'P' + number - 1);
            if held.any() {
                format!("\x1b[1;{parameter}{letter}")
            } else {
                format!("\x1bO{letter}")
            }
        }
        WindowKey::F(number @ 5..=12) => {
            const CODES: [u8; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
            tilde(CODES[usize::from(number - 5)])
        }
        WindowKey::F(_) => String::new(),
        WindowKey::Enter => alt_prefixed("\r", held),
        WindowKey::Escape => "\x1b".to_string(),
        WindowKey::Tab if held.shift => "\x1b[Z".to_string(),
        WindowKey::Tab => "\t".to_string(),
        WindowKey::Backspace => alt_prefixed("\x7f", held),
        WindowKey::Text(text) => typed(text, held),
    };
    text.into_bytes()
}

fn alt_prefixed(text: &str, held: Held) -> String {
    if held.alt {
        format!("\x1b{text}")
    } else {
        text.to_string()
    }
}

/// A character typed: with Ctrl a letter's control code (Ctrl+C is 3), with Alt after an ESC.
fn typed(text: &str, held: Held) -> String {
    let mut chars = text.chars();
    let single = chars.next().filter(|_| chars.as_str().is_empty());
    let text = match single {
        Some(ch) if held.ctrl && ch.is_ascii_alphabetic() => {
            char::from(ch.to_ascii_uppercase() as u8 & 0x1f).to_string()
        }
        _ => text.to_string(),
    };
    alt_prefixed(&text, held)
}

/// The most wheel notches one turn is written as.
const MOST_NOTCHES: u32 = 10;

/// The bytes of SGR's mouse report for `mouse` at the cell `cell` (from 0) with `held`.
pub fn mouse_bytes(mouse: WindowMouse, cell: (u16, u16), held: Held) -> Vec<u8> {
    let button = |button: WindowButton| match button {
        WindowButton::Left => 0,
        WindowButton::Middle => 1,
        WindowButton::Right => 2,
    };
    let (code, end) = match mouse {
        WindowMouse::Press(pressed) => (button(pressed), 'M'),
        WindowMouse::Release(released) => (button(released), 'm'),
        WindowMouse::Wheel(notches) if notches > 0 => (64, 'M'),
        WindowMouse::Wheel(_) => (65, 'M'),
    };
    let code =
        code + 4 * u16::from(held.shift) + 8 * u16::from(held.alt) + 16 * u16::from(held.ctrl);
    // A wheel turns a few notches at a time: an absurd turn is not written a million times.
    let count = match mouse {
        WindowMouse::Wheel(notches) => notches.unsigned_abs().clamp(1, MOST_NOTCHES),
        _ => 1,
    };
    let one = format!(
        "\x1b[<{code};{};{}{end}",
        u32::from(cell.0) + 1,
        u32::from(cell.1) + 1
    );
    one.repeat(usize::try_from(count).unwrap_or(1)).into_bytes()
}

#[cfg(test)]
#[path = "encode_tests.rs"]
mod tests;
