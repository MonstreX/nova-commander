//! A terminal's input as the console's records (far2l's `TTYInputSequenceParser`: its behaviour, not
//! its code; ADR-0017): what a terminal sends for the keys, the mouse and the focus turned into the
//! records Windows' console gives, so `app::console_input` reads both alike. The keys of xterm and its
//! kin (CSI and SS3 with the modifiers, the Linux console's F1..F5, rxvt's Home and End, far2l's
//! Ctrl+digits), the keypad's application keys, Alt as a leading ESC, the SGR and X10 mouse with a
//! double click of its own, the focus, and Windows Terminal's win32-input-mode: whole records with the
//! keys going up, the modifiers held and the right Ctrl, ConPTY's own sequences carried inside them.
//! Pure: the Linux reader (`platform::linux::input`) gives it the bytes and the time.

use std::time::{Duration, Instant};

use super::input::{ConsoleRecord, ControlKeys, KeyRecord, TerminalAnswers};

pub mod encode;
mod keys;
mod mouse;
mod sequence;
#[cfg(test)]
mod tests;

use sequence::{Event, Step, TerminalReport};

/// How long the start of a sequence waits for the rest before it is what it says alone (a lone ESC
/// the Esc key: far2l's `--ee`, 100 ms).
pub const ESC_WAIT: Duration = Duration::from_millis(100);

/// How long the modifiers of a plain terminal's key count as held. It tells no key going up, and a key
/// held down repeats sooner; then they are let go, so the key bar comes back to the plain keys.
pub const HELD_FOR: Duration = Duration::from_secs(1);

/// The bytes read and not yet records, and what is kept between them.
#[derive(Debug, Clone)]
pub struct Parser {
    /// The terminal's bytes not yet a whole key.
    outer: Vec<u8>,
    /// The characters win32-input-mode's records carry (ConPTY's mouse and focus sequences, a paste).
    inner: Vec<u8>,
    /// The first half of a pair carried as a record's character.
    high_surrogate: Option<u16>,
    /// When bytes last came.
    came: Option<Instant>,
    /// Until when a plain terminal's modifiers count as held.
    held_until: Option<Instant>,
    /// The terminal speaks win32-input-mode: its records tell the modifiers going up.
    win32: bool,
    mouse: mouse::Mouse,
    /// What the terminal answered of itself (U12b): no record, the reader asks for it.
    answers: TerminalAnswers,
}

impl Parser {
    pub fn new(double_click: Duration) -> Self {
        Self {
            outer: Vec::new(),
            inner: Vec::new(),
            high_surrogate: None,
            came: None,
            held_until: None,
            win32: false,
            mouse: mouse::Mouse::new(double_click),
            answers: TerminalAnswers::default(),
        }
    }

    /// What the terminal answered of itself so far.
    pub fn answers(&self) -> TerminalAnswers {
        self.answers
    }

    /// The records of `bytes` come at `now`, with those of the bytes before them they completed.
    pub fn feed(&mut self, bytes: &[u8], now: Instant) -> Vec<ConsoleRecord> {
        self.outer.extend_from_slice(bytes);
        self.came = Some(now);
        let mut records = Vec::new();
        self.drain(false, now, &mut records);
        records
    }

    /// When [`Parser::tick`] has something to do: a sequence waited for long enough, modifiers to let go.
    pub fn deadline(&self) -> Option<Instant> {
        let waiting = !(self.outer.is_empty() && self.inner.is_empty());
        let wait_end = self.came.filter(|_| waiting).map(|came| came + ESC_WAIT);
        [wait_end, self.held_until].into_iter().flatten().min()
    }

    /// What time alone makes of what is kept at `now`: a sequence not whole after [`ESC_WAIT`] is what
    /// it says so far; a plain terminal's modifiers are let go after [`HELD_FOR`].
    pub fn tick(&mut self, now: Instant) -> Vec<ConsoleRecord> {
        let mut records = Vec::new();
        if self.came.is_some_and(|came| now >= came + ESC_WAIT) {
            self.drain(true, now, &mut records);
        }
        if self.held_until.is_some_and(|until| now >= until) {
            self.held_until = None;
            // No key: only the modifiers held, none.
            records.push(ConsoleRecord::Key(KeyRecord {
                down: false,
                virtual_key: 0,
                unit: 0,
                control: ControlKeys::default(),
            }));
        }
        records
    }

    fn drain(&mut self, idle: bool, now: Instant, records: &mut Vec<ConsoleRecord>) {
        while let Some(event) = next_event(&mut self.outer, idle) {
            match event {
                // A record with no key carries a character of something else: read on its own.
                Event::Win32(record) if record.virtual_key == 0 => {
                    self.win32 = true;
                    if record.down {
                        self.carry(record.unit);
                    }
                    while let Some(event) = next_event(&mut self.inner, idle) {
                        self.emit(event, now, records);
                    }
                }
                other => self.emit(other, now, records),
            }
        }
        while let Some(event) = next_event(&mut self.inner, idle) {
            self.emit(event, now, records);
        }
    }

    /// A record's character into the inner bytes.
    fn carry(&mut self, unit: u16) {
        let units: Vec<u16> = match (self.high_surrogate.take(), unit) {
            (_, 0) => return,
            (_, 0xD800..=0xDBFF) => {
                self.high_surrogate = Some(unit);
                return;
            }
            (Some(high), 0xDC00..=0xDFFF) => vec![high, unit],
            _ => vec![unit],
        };
        for ch in char::decode_utf16(units).flatten() {
            let mut buffer = [0_u8; 4];
            self.inner
                .extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
        }
    }

    fn emit(&mut self, event: Event, now: Instant, records: &mut Vec<ConsoleRecord>) {
        match event {
            Event::Key(key) => {
                self.note_held(key.control, now);
                key_records(key, records);
            }
            Event::Mouse(report) => {
                if let Some(record) = self.mouse.record(report, now) {
                    self.note_held(record.control, now);
                    records.push(ConsoleRecord::Mouse(record));
                }
            }
            Event::Focus(focused) => {
                self.held_until = None;
                records.push(ConsoleRecord::Focus(focused));
            }
            Event::Win32(record) => {
                self.win32 = true;
                self.held_until = None;
                records.push(ConsoleRecord::Key(record));
            }
            Event::Reported(TerminalReport::Sixel) => self.answers.sixel = true,
            Event::Reported(TerminalReport::Cell(width, height)) => {
                self.answers.cell = Some((width, height));
            }
            Event::Nothing => {}
        }
    }

    /// A plain terminal's modifiers with a key: held for a while, none at once.
    fn note_held(&mut self, control: ControlKeys, now: Instant) {
        let any = control != ControlKeys::default();
        self.held_until = (any && !self.win32).then(|| now + HELD_FOR);
    }
}

/// The next event of `bytes`, taken off them; `None` while what is there is not whole (`idle`: never).
fn next_event(bytes: &mut Vec<u8>, idle: bool) -> Option<Event> {
    if bytes.is_empty() {
        return None;
    }
    let (taken, event) = match sequence::parse(bytes) {
        Step::Took(taken, event) => (taken, event),
        Step::More if idle => sequence::expire(bytes),
        Step::More => return None,
    };
    bytes.drain(..taken.min(bytes.len()));
    Some(event)
}

/// A key going down and up; a character past the first plane goes down as its two halves.
fn key_records(key: keys::Key, records: &mut Vec<ConsoleRecord>) {
    let mut units = [0_u16; 2];
    let units: &[u16] = match key.ch {
        Some(ch) => ch.encode_utf16(&mut units),
        None => &[0],
    };
    let record = |down: bool, unit: u16| {
        ConsoleRecord::Key(KeyRecord {
            down,
            virtual_key: key.virtual_key,
            unit,
            control: key.control,
        })
    };
    for unit in units {
        records.push(record(true, *unit));
    }
    records.push(record(false, units.last().copied().unwrap_or(0)));
}
