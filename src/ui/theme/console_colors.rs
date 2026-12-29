//! Keeps the console's own 16 colours those of the theme on screen (ADR-0008 §8, FAR's `SetPalette`)
//! and gives the console its colours back when the program ends, a panic included. A command may change
//! them and a detach brings another console: they are set again then (FAR's `SetPalette`).

use std::io::{self, Stdout, Write};

use super::{ConsolePalette, ConsoleTable, console_palette, restore_sequence};
use crate::platform;
use crate::platform::user_console::{takes_sequences, with_sequences};

pub struct ConsoleColors<W: Write = Stdout> {
    out: W,
    enabled: bool,
    /// The colours the console had before this program.
    own: Option<ConsoleTable>,
    /// What the console has been told last.
    applied: Option<ConsolePalette>,
    /// A command had the console since: what it has now is not known.
    stale: bool,
    /// The console's window they were read of.
    window: usize,
    /// What sets the table of a console that takes no sequences.
    set_table: Option<fn(&ConsoleTable)>,
}

impl ConsoleColors {
    /// `enabled`: FAR's "Classic palette"; off, the console is left as it is.
    pub fn new(enabled: bool) -> Self {
        let mut colors =
            Self::with_output(enabled, platform::process::console_colors(), io::stdout());
        if !takes_sequences() {
            colors.set_table = Some(platform::process::set_console_colors);
        }
        colors.window = platform::process::console_window();
        colors
    }

    /// A command had the console: the colours are to be set again. Whether the program has another
    /// console since, whose own colours are kept now.
    pub fn console_written(&mut self) -> bool {
        let window = platform::process::console_window();
        let another = window != self.window;
        self.window = window;
        self.written(another.then(platform::process::console_colors));
        another
    }
}

impl<W: Write> ConsoleColors<W> {
    fn with_output(enabled: bool, own: Option<ConsoleTable>, out: W) -> Self {
        Self {
            out,
            enabled,
            own,
            applied: None,
            stale: false,
            window: 0,
            set_table: None,
        }
    }

    /// The colours to be set again; `another`: a new console's own.
    fn written(&mut self, another: Option<Option<ConsoleTable>>) {
        self.stale = true;
        if let Some(own) = another {
            self.own = own;
            self.applied = None;
        }
    }

    /// Called after a draw: tells the console when the theme on screen changed its colours. Whether all is
    /// to be drawn anew: without sequences a cell has the nearest of the colours the table had till now.
    pub fn update(&mut self) -> io::Result<bool> {
        let wanted = console_palette();
        if !self.enabled || (self.applied == Some(wanted) && !self.stale) {
            return Ok(false);
        }
        if let Some(set) = self.set_table {
            if let Some(own) = &self.own {
                set(&wanted.table(own));
            }
        } else {
            self.out
                .write_all(wanted.sequence(self.own.as_ref()).as_bytes())?;
            self.out.flush()?;
        }
        self.applied = Some(wanted);
        self.stale = false;
        Ok(self.set_table.is_some())
    }
}

impl<W: Write> Drop for ConsoleColors<W> {
    fn drop(&mut self) {
        if self.applied.is_none() {
            return;
        }
        if let (Some(set), Some(own)) = (self.set_table, &self.own) {
            set(own);
        } else if self.set_table.is_none() {
            let sequence = restore_sequence(self.own.as_ref());
            with_sequences(&mut || {
                // Nothing can be done about a console that no longer listens.
                let _ = self.out.write_all(sequence.as_bytes());
                let _ = self.out.flush();
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Theme, resolve, set_current};
    use super::*;

    fn written(buffer: &[u8]) -> String {
        String::from_utf8_lossy(buffer).into_owned()
    }

    #[test]
    fn the_colours_are_sent_once_and_taken_back_at_the_end() {
        set_current(Theme::far());
        let mut buffer = Vec::new();
        {
            let mut colors = ConsoleColors::with_output(true, None, &mut buffer);
            colors.update().unwrap();
            colors.update().unwrap();
        }
        let text = written(&buffer);
        assert_eq!(text.matches("\x1b]4;4;").count(), 1, "{text:?}");
        assert!(text.ends_with(&restore_sequence(None)), "{text:?}");
    }

    #[test]
    fn a_console_without_sequences_has_its_table_set() {
        thread_local! {
            static SET: std::cell::RefCell<Vec<ConsoleTable>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        set_current(Theme::far());
        let own = [(0x12, 0x34, 0x56); 16];
        let mut buffer = Vec::new();
        {
            let mut colors = ConsoleColors::with_output(true, Some(own), &mut buffer);
            colors.set_table = Some(|table| SET.with(|set| set.borrow_mut().push(*table)));
            assert!(colors.update().unwrap(), "to be drawn anew");
            assert!(!colors.update().unwrap());
        }
        let set = SET.with(std::cell::RefCell::take);
        assert_eq!(set, [console_palette().table(&own), own]);
        assert_eq!(set[0][4], (0, 0, 0x80), "the theme's blue");
        assert!(buffer.is_empty(), "no sequence");
    }

    #[test]
    fn after_a_command_they_are_set_again_and_a_new_console_keeps_its_own() {
        set_current(Theme::far());
        let (own, new) = ([(0x12, 0x34, 0x56); 16], [(0x65, 0x43, 0x21); 16]);
        let mut buffer = Vec::new();
        {
            let mut colors = ConsoleColors::with_output(true, Some(own), &mut buffer);
            colors.update().unwrap();
            colors.written(None);
            colors.update().unwrap();
            colors.update().unwrap();
            colors.written(Some(Some(new)));
            colors.update().unwrap();
        }
        let text = written(&buffer);
        let sequence = |own| console_palette().sequence(Some(own));
        let expected = [sequence(&own), sequence(&own), sequence(&new)].concat();
        assert_eq!(text, expected + &restore_sequence(Some(&new)));
    }

    #[test]
    fn the_console_gets_back_the_colours_it_had() {
        set_current(Theme::far());
        let own = [(0x12, 0x34, 0x56); 16];
        let mut buffer = Vec::new();
        {
            let mut colors = ConsoleColors::with_output(true, Some(own), &mut buffer);
            colors.update().unwrap();
        }
        let text = written(&buffer);
        assert!(text.ends_with(&restore_sequence(Some(&own))), "{text:?}");
        assert_eq!(
            text.matches("rgb:12/34/56").count(),
            32,
            "at the start and at the end"
        );
    }

    #[test]
    fn a_panic_gives_the_console_its_colours_back_too() {
        set_current(Theme::far());
        let mut buffer = Vec::new();
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut colors = ConsoleColors::with_output(true, None, &mut buffer);
            colors.update().unwrap();
            panic!("a crash while the program runs");
        }));
        assert!(unwound.is_err());
        assert!(written(&buffer).ends_with(&restore_sequence(None)));
    }

    #[test]
    fn another_theme_sends_its_colours() {
        set_current(Theme::far());
        let mut buffer = Vec::new();
        {
            let mut colors = ConsoleColors::with_output(true, None, &mut buffer);
            colors.update().unwrap();
            set_current(resolve("nc5", &|_| None));
            colors.update().unwrap();
        }
        set_current(Theme::far());
        let text = written(&buffer);
        assert!(text.contains("\x1b]4;4;rgb:00/00/80"), "{text:?}");
        assert!(text.contains("\x1b]4;4;rgb:00/00/aa"), "{text:?}");
    }

    #[test]
    fn switched_off_the_console_is_left_alone() {
        set_current(Theme::far());
        let mut buffer = Vec::new();
        {
            let mut colors = ConsoleColors::with_output(false, None, &mut buffer);
            colors.update().unwrap();
        }
        assert!(buffer.is_empty());
    }
}
