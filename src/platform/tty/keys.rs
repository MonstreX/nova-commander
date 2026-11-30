//! The keys a plain terminal tells by their bytes, as the console names them: the virtual key, the
//! character it types, the modifiers (far2l's `TTYInputSequenceParser` tables, its behaviour).

use crate::platform::input::{ControlKeys, key as vk};

/// A key from a plain terminal: it goes down and up at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub virtual_key: u16,
    /// What it types; `None` for a key typing nothing (the console's unit 0).
    pub ch: Option<char>,
    pub control: ControlKeys,
}

/// The Windows virtual-key codes of the US layout's punctuation keys.
const OEM_1: u16 = 0xBA;
const OEM_PLUS: u16 = 0xBB;
const OEM_COMMA: u16 = 0xBC;
const OEM_MINUS: u16 = 0xBD;
const OEM_PERIOD: u16 = 0xBE;
const OEM_2: u16 = 0xBF;
const OEM_3: u16 = 0xC0;
const OEM_4: u16 = 0xDB;
const OEM_5: u16 = 0xDC;
const OEM_6: u16 = 0xDD;
const OEM_7: u16 = 0xDE;
const SPACE: u16 = 0x20;

const CTRL: ControlKeys = ControlKeys {
    shift: false,
    left_ctrl: true,
    right_ctrl: false,
    left_alt: false,
    right_alt: false,
};

/// A key typing nothing.
pub const fn named(virtual_key: u16, control: ControlKeys) -> Key {
    Key {
        virtual_key,
        ch: None,
        control,
    }
}

/// The modifiers of xterm's parameter (`1 + shift + 2 alt + 4 ctrl`; 0 or 1 for none).
pub fn modifiers(parameter: u32) -> ControlKeys {
    let bits = parameter.saturating_sub(1);
    ControlKeys {
        shift: bits & 1 != 0,
        left_alt: bits & 2 != 0,
        left_ctrl: bits & 4 != 0,
        ..ControlKeys::default()
    }
}

/// A byte below 0x80 other than ESC: a control code (far2l's: Ctrl with a letter, `\`, `]`, `6`, `7`,
/// Ctrl+Space, Backspace, Tab, Enter) or a character.
pub fn byte(byte: u8) -> Option<Key> {
    Some(match byte {
        0x00 => Key {
            virtual_key: SPACE,
            ch: Some(' '),
            control: CTRL,
        },
        0x08 | 0x7F => named(vk::BACK, ControlKeys::default()),
        0x09 => named(vk::TAB, ControlKeys::default()),
        0x0D => named(vk::RETURN, ControlKeys::default()),
        0x1C => named(OEM_5, CTRL),
        0x1D => named(OEM_6, CTRL),
        0x1E => named(u16::from(b'6'), CTRL),
        0x1F => named(u16::from(b'7'), CTRL),
        0x01..=0x1A => named(u16::from(b'A' + byte - 1), CTRL),
        0x20..=0x7E => character(char::from(byte)),
        _ => return None,
    })
}

/// A character typed: its key on the US layout where it has one (an upper case letter with Shift, as
/// the console tells it), none for the rest.
pub fn character(ch: char) -> Key {
    let shift = ch.is_ascii_uppercase();
    let virtual_key = match ch {
        'a'..='z' | 'A'..='Z' => code(ch.to_ascii_uppercase()),
        '0'..='9' => code(ch),
        ' ' => SPACE,
        ';' => OEM_1,
        '=' => OEM_PLUS,
        ',' => OEM_COMMA,
        '-' => OEM_MINUS,
        '.' => OEM_PERIOD,
        '/' => OEM_2,
        '`' => OEM_3,
        '[' => OEM_4,
        '\\' => OEM_5,
        ']' => OEM_6,
        '\'' => OEM_7,
        _ => 0,
    };
    Key {
        virtual_key,
        ch: Some(ch),
        control: ControlKeys {
            shift,
            ..ControlKeys::default()
        },
    }
}

/// An ASCII character's code (the virtual key of a letter or a digit is its upper case code).
fn code(ch: char) -> u16 {
    u16::try_from(u32::from(ch)).unwrap_or(0)
}

/// `key` after ESC: with Alt; the shifted digits and `+` of the US layout are Alt+Shift on their keys
/// (far2l's table), so Alt+Shift+0..9 is told by its key.
pub fn with_alt(key: Key) -> Key {
    let mut key = key;
    key.control.left_alt = true;
    let shifted = key.ch.and_then(|ch| match ch {
        '+' => Some(OEM_PLUS),
        _ => ")!@#$%^&*("
            .chars()
            .position(|digit| digit == ch)
            .and_then(|at| u16::try_from(at).ok())
            .map(|at| u16::from(b'0') + at),
    });
    if let Some(virtual_key) = shifted {
        key.virtual_key = virtual_key;
        key.control.shift = true;
    }
    key
}

/// The key of xterm's `CSI number ~` (with the Linux console's and rxvt's Home and End, far2l's
/// Shift+F1..F8, Ctrl+0..9 and Ctrl+Enter); `None` for a number naming no key.
pub fn tilde(number: u32, control: ControlKeys) -> Option<Key> {
    let shifted = ControlKeys {
        shift: true,
        ..control
    };
    let function = |n: u16| vk::F1 + n - 1;
    Some(match number {
        1 | 7 => named(vk::HOME, control),
        2 => named(vk::INSERT, control),
        3 => named(vk::DELETE, control),
        4 | 8 => named(vk::END, control),
        5 => named(vk::PRIOR, control),
        6 => named(vk::NEXT, control),
        11..=15 => named(function(u16::try_from(number - 10).ok()?), control),
        17..=21 => named(function(u16::try_from(number - 11).ok()?), control),
        23 | 24 => named(function(u16::try_from(number - 12).ok()?), control),
        25 | 26 => named(function(u16::try_from(number - 24).ok()?), shifted),
        28 | 29 => named(function(u16::try_from(number - 25).ok()?), shifted),
        31..=34 => named(function(u16::try_from(number - 26).ok()?), shifted),
        50..=59 => named(u16::from(b'0') + u16::try_from(number - 50).ok()?, control),
        60 => named(vk::RETURN, control),
        _ => return None,
    })
}

/// The key of a final letter of CSI or SS3: the cursor keys, Home, End, the keypad's 5, F1..F4.
pub fn lettered(letter: u8, control: ControlKeys) -> Option<Key> {
    let virtual_key = match letter {
        b'A' => vk::UP,
        b'B' => vk::DOWN,
        b'C' => vk::RIGHT,
        b'D' => vk::LEFT,
        b'H' => vk::HOME,
        b'F' => vk::END,
        b'E' => vk::CLEAR,
        b'P' => vk::F1,
        b'Q' => vk::F1 + 1,
        b'R' => vk::F1 + 2,
        b'S' => vk::F1 + 3,
        _ => return None,
    };
    Some(named(virtual_key, control))
}

/// A key of the numeric keypad in the application mode (`SS3 j`..`SS3 y`): it types its character.
pub fn keypad(letter: u8, control: ControlKeys) -> Option<Key> {
    let (virtual_key, ch) = match letter {
        b'p'..=b'y' => {
            let digit = letter - b'p';
            (vk::NUMPAD0 + u16::from(digit), char::from(b'0' + digit))
        }
        b'j' => (vk::MULTIPLY, '*'),
        b'k' => (vk::ADD, '+'),
        b'm' => (vk::SUBTRACT, '-'),
        b'n' => (vk::DECIMAL, '.'),
        b'o' => (vk::DIVIDE, '/'),
        b'M' => return Some(named(vk::RETURN, control)),
        _ => return None,
    };
    Some(Key {
        virtual_key,
        ch: Some(ch),
        control,
    })
}
