//! What the bytes at the start of a terminal's input are: a key, a mouse report, a focus report, one of
//! win32-input-mode's records, or a sequence the program has no use for (skipped whole); or not yet
//! whole (far2l's `ParseIntoPending` and `ParseEscapeSequence`).

use super::keys::{self, Key};
use super::mouse::Report;
use crate::platform::input::{ControlKeys, KeyRecord, key as vk};

const ESC: u8 = 0x1B;
const BEL: u8 = 0x07;
/// The longest sequence waited for; a longer one never ending is skipped.
const LONGEST: usize = 64;
/// The longest string (OSC, DCS, APC) waited for.
const LONGEST_STRING: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Key(Key),
    Mouse(Report),
    Focus(bool),
    /// Windows Terminal's whole record (`CSI Vk;Sc;Uc;Kd;Cs;Rc _`).
    Win32(KeyRecord),
    /// The terminal's answer to the program's question (U12b).
    Reported(TerminalReport),
    /// Nothing the program uses.
    Nothing,
}

/// One answer of the terminal (U12b): it draws sixel pictures (its primary device attributes,
/// `CSI ? 6x ; ... c`, name 4), or its cell's pixels (`CSI 6 ; height ; width t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalReport {
    Sixel,
    Cell(u16, u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The first `n` bytes made this.
    Took(usize, Event),
    /// A sequence not whole yet.
    More,
}

/// The first event of `bytes`.
pub fn parse(bytes: &[u8]) -> Step {
    match bytes.first() {
        None => Step::More,
        Some(&ESC) => escape(bytes),
        Some(&byte) if byte < 0x80 => {
            Step::Took(1, keys::byte(byte).map_or(Event::Nothing, Event::Key))
        }
        Some(_) => utf8(bytes),
    }
}

/// What the bytes not whole yet are once nothing more came in time (far2l's idle expiry): ESC alone
/// is the Esc key, so is ESC ESC; ESC and a byte is Alt with that key (ESC `[` Alt+[, ESC `O`
/// Alt+Shift+O); a longer ESC sequence gives Esc and the rest is read afresh; half a character is lost.
pub fn expire(bytes: &[u8]) -> (usize, Event) {
    let esc = Event::Key(keys::named(vk::ESCAPE, ControlKeys::default()));
    match bytes {
        [ESC] | [ESC, ESC] => (bytes.len(), esc),
        [ESC, byte] if *byte < 0x80 => (
            2,
            keys::byte(*byte).map_or(Event::Nothing, |key| Event::Key(keys::with_alt(key))),
        ),
        [ESC, ..] => (1, esc),
        _ => (1, Event::Nothing),
    }
}

/// A sequence after ESC, or Alt with the key after it.
fn escape(bytes: &[u8]) -> Step {
    let Some(&next) = bytes.get(1) else {
        return Step::More;
    };
    match next {
        b'[' => csi(bytes),
        b'O' => ss3(bytes),
        b']' | b'P' | b'_' => string(bytes),
        // ESC ESC and a key: the key with Alt (far2l's); ESC ESC alone waits to be Esc.
        ESC => match bytes.get(2) {
            None => Step::More,
            Some(_) => match escape(&bytes[1..]) {
                Step::Took(n, event) => Step::Took(n + 1, alt(event)),
                Step::More => Step::More,
            },
        },
        _ => match parse(&bytes[1..]) {
            Step::Took(n, event) => Step::Took(n + 1, alt(event)),
            Step::More => Step::More,
        },
    }
}

fn alt(event: Event) -> Event {
    match event {
        Event::Key(key) => Event::Key(keys::with_alt(key)),
        other => other,
    }
}

/// `ESC [`: the mouse, the Linux console's F1..F5 (`ESC [ [ A`), or a CSI to its final byte.
fn csi(bytes: &[u8]) -> Step {
    match bytes.get(2) {
        None => Step::More,
        Some(b'<') => sgr_mouse(bytes),
        Some(b'M') => x10_mouse(bytes),
        Some(b'[') => match bytes.get(3) {
            None => Step::More,
            Some(&letter @ b'A'..=b'E') => {
                let key = keys::named(vk::F1 + u16::from(letter - b'A'), ControlKeys::default());
                Step::Took(4, Event::Key(key))
            }
            Some(_) => Step::Took(3, Event::Nothing),
        },
        Some(_) => {
            let body = &bytes[2..];
            match body.iter().position(|byte| (0x40..=0x7E).contains(byte)) {
                Some(end) if body[..end].iter().all(|byte| (0x20..=0x3F).contains(byte)) => {
                    Step::Took(2 + end + 1, csi_event(&body[..end], body[end]))
                }
                // A byte that belongs to no CSI: ESC [ is dropped, the rest read afresh.
                Some(_) => Step::Took(2, Event::Nothing),
                None if body.iter().all(|byte| (0x20..=0x3F).contains(byte))
                    && body.len() < LONGEST =>
                {
                    Step::More
                }
                None => Step::Took(2, Event::Nothing),
            }
        }
    }
}

/// A CSI's parameters as numbers (an empty one is 0); `None` when they are more than numbers.
fn numbers(parameters: &[u8]) -> Option<Vec<u32>> {
    if parameters.is_empty() {
        return Some(Vec::new());
    }
    parameters
        .split(|byte| *byte == b';')
        .map(|part| {
            part.iter().try_fold(0_u32, |number, byte| {
                byte.is_ascii_digit().then(|| {
                    number
                        .saturating_mul(10)
                        .saturating_add(u32::from(byte - b'0'))
                })
            })
        })
        .collect()
}

fn csi_event(parameters: &[u8], last: u8) -> Event {
    if let (Some(b'?'), b'c') = (parameters.first(), last) {
        return attributes(&parameters[1..]);
    }
    let Some(numbers) = numbers(parameters) else {
        return Event::Nothing;
    };
    let key = |key: Option<Key>| key.map_or(Event::Nothing, Event::Key);
    match (last, numbers.as_slice()) {
        (b'_', _) => win32(&numbers),
        (b'I', []) => Event::Focus(true),
        (b'O', []) => Event::Focus(false),
        (b'Z', []) => key(Some(keys::named(
            vk::TAB,
            ControlKeys {
                shift: true,
                ..ControlKeys::default()
            },
        ))),
        // `CSI A`, the old `CSI 5 A` and `CSI 1 ; 5 A`.
        (b'A'..=b'H', []) => key(keys::lettered(last, ControlKeys::default())),
        (b'A'..=b'H', [modifier]) | (b'A'..=b'H' | b'P'..=b'S', [_, modifier]) => {
            key(keys::lettered(last, keys::modifiers(*modifier)))
        }
        (b'~', [number]) => key(keys::tilde(*number, ControlKeys::default())),
        (b'~', [number, modifier]) => key(keys::tilde(*number, keys::modifiers(*modifier))),
        // XTWINOPS' answer to `CSI 16 t`: a cell's height and width in pixels.
        (b't', [6, height, width]) if *height > 0 && *width > 0 => Event::Reported(
            TerminalReport::Cell(cell_pixels(*width), cell_pixels(*height)),
        ),
        _ => Event::Nothing,
    }
}

/// The primary device attributes (`CSI ? 64 ; 1 ; 4 ; 22 c`): a VT220 or later (a class from 62 up)
/// naming 4 draws sixel pictures; an older one's numbers after its class are no attributes, and a
/// terminal without sixel tells the program nothing it uses.
fn attributes(parameters: &[u8]) -> Event {
    let sixel = numbers(parameters).is_some_and(|numbers| match numbers.split_first() {
        Some((class, rest)) => *class >= 62 && rest.contains(&4),
        None => false,
    });
    match sixel {
        true => Event::Reported(TerminalReport::Sixel),
        false => Event::Nothing,
    }
}

fn cell_pixels(number: u32) -> u16 {
    u16::try_from(number).unwrap_or(u16::MAX)
}

/// win32-input-mode's record: the virtual key, the scan code, the character, down, the control keys'
/// state, the repeat count; a value left out is 0.
fn win32(numbers: &[u32]) -> Event {
    if numbers.len() > 6 {
        return Event::Nothing;
    }
    let at = |index: usize| numbers.get(index).copied().unwrap_or(0);
    let state = at(4);
    let on = |flag: u32| state & flag != 0;
    Event::Win32(KeyRecord {
        down: at(3) != 0,
        virtual_key: u16::try_from(at(0)).unwrap_or(0),
        unit: u16::try_from(at(2)).unwrap_or(0),
        // The console's `RIGHT_ALT_PRESSED` 1, `LEFT_ALT_PRESSED` 2, `RIGHT_CTRL_PRESSED` 4,
        // `LEFT_CTRL_PRESSED` 8, `SHIFT_PRESSED` 16.
        control: ControlKeys {
            right_alt: on(0x01),
            left_alt: on(0x02),
            right_ctrl: on(0x04),
            left_ctrl: on(0x08),
            shift: on(0x10),
        },
    })
}

/// `ESC O`: SS3 with a letter (and the old modifier digit before it), the keypad's application keys;
/// another byte makes it Alt+Shift+O (far2l leaves that out).
fn ss3(bytes: &[u8]) -> Step {
    let body = &bytes[2..];
    let digits = body.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let Some(&last) = body.get(digits) else {
        return if digits < 3 {
            Step::More
        } else {
            Step::Took(2, Event::Nothing)
        };
    };
    let modifier = std::str::from_utf8(&body[..digits])
        .ok()
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(1);
    let control = keys::modifiers(modifier);
    match keys::lettered(last, control).or_else(|| keys::keypad(last, control)) {
        Some(key) => Step::Took(2 + digits + 1, Event::Key(key)),
        None => {
            let key = keys::with_alt(keys::character('O'));
            Step::Took(2, Event::Key(key))
        }
    }
}

/// OSC, DCS or APC to BEL or ST: nothing the program asked for.
fn string(bytes: &[u8]) -> Step {
    let body = &bytes[2..];
    let bel = body.iter().position(|byte| *byte == BEL).map(|at| at + 1);
    let st = body
        .windows(2)
        .position(|pair| pair == [ESC, b'\\'])
        .map(|at| at + 2);
    match [bel, st].into_iter().flatten().min() {
        Some(end) => Step::Took(2 + end, Event::Nothing),
        None if body.len() < LONGEST_STRING => Step::More,
        None => Step::Took(2, Event::Nothing),
    }
}

/// SGR's mouse report: `ESC [ < code ; column ; row M` (pressed or moved), `m` for a release.
fn sgr_mouse(bytes: &[u8]) -> Step {
    let body = &bytes[3..];
    let Some(end) = body.iter().position(|byte| matches!(byte, b'M' | b'm')) else {
        let waiting = body
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b';');
        return if waiting && body.len() < LONGEST {
            Step::More
        } else {
            Step::Took(3, Event::Nothing)
        };
    };
    let event = match numbers(&body[..end]).as_deref() {
        Some(&[code, column, row]) => Event::Mouse(Report {
            code,
            column: cell(column),
            row: cell(row),
            release: body[end] == b'm',
        }),
        _ => Event::Nothing,
    };
    Step::Took(3 + end + 1, event)
}

/// X10's mouse report: `ESC [ M` and three bytes, each 32 on: the code, the column, the row.
fn x10_mouse(bytes: &[u8]) -> Step {
    let [code, column, row] = match bytes.get(3..6) {
        Some(&[code, column, row]) => {
            [code, column, row].map(|byte| u32::from(byte).saturating_sub(32))
        }
        _ => return Step::More,
    };
    let report = Report {
        code,
        column: cell(column),
        row: cell(row),
        release: false,
    };
    Step::Took(6, Event::Mouse(report))
}

/// A cell from xterm's number counted from 1.
fn cell(number: u32) -> u16 {
    u16::try_from(number.saturating_sub(1)).unwrap_or(u16::MAX)
}

/// A character of two to four bytes.
fn utf8(bytes: &[u8]) -> Step {
    let width = match bytes[0] {
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => return Step::Took(1, Event::Nothing),
    };
    let Some(whole) = bytes.get(..width) else {
        return Step::More;
    };
    match std::str::from_utf8(whole)
        .ok()
        .and_then(|text| text.chars().next())
    {
        Some(ch) => Step::Took(width, Event::Key(keys::character(ch))),
        None => Step::Took(1, Event::Nothing),
    }
}
