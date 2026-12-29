//! Lines shown on the user screen a screen at a time (FAR's `pager` in `cmdline.cpp`): when the screen is
//! full a key is waited for - Space and PgDn go on by a screen, End to the end, Esc and Ctrl+C stop, any
//! other key goes on by a row.

use std::io;

use unicode_width::UnicodeWidthStr as _;

use crate::platform::input::{KeyRecord, key};

/// The rows and columns the lines are shown in.
#[derive(Debug, Clone, Copy)]
pub(super) struct Page {
    pub rows: u16,
    pub columns: u16,
    /// The rows of the command line and the key bar, which come back under the lines.
    pub kept: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Go {
    Row,
    Screen,
    End,
    Stop,
}

fn told_by(record: KeyRecord) -> Go {
    const CANCEL: u16 = 0x03;
    const SPACE: u16 = 0x20;
    const C: u16 = 0x43;
    match record.virtual_key {
        key::ESCAPE | CANCEL => Go::Stop,
        C if record.control.modifiers().ctrl => Go::Stop,
        SPACE | key::NEXT => Go::Screen,
        key::END => Go::End,
        _ => Go::Row,
    }
}

/// Shows `lines` with `print`; `wait` gives the next key pressed.
pub(super) fn show(
    lines: &[String],
    page: Page,
    print: &mut dyn FnMut(&str) -> io::Result<()>,
    wait: &mut dyn FnMut() -> io::Result<KeyRecord>,
) -> io::Result<()> {
    let columns = usize::from(page.columns).max(1);
    let kept = usize::from(page.kept);
    let mut room = usize::from(page.rows).saturating_sub(1);
    let mut used = kept;
    for line in lines {
        let needed = line.width().div_ceil(columns).max(1);
        if used.saturating_add(needed) > room {
            match told_by(wait()?) {
                Go::Stop => return Ok(()),
                Go::Screen => used = kept,
                Go::End => room = usize::MAX,
                Go::Row => used = used.saturating_sub(1),
            }
        }
        print(line)?;
        used = used.saturating_add(needed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::input::ControlKeys;

    fn pressed(virtual_key: u16) -> KeyRecord {
        KeyRecord {
            down: true,
            virtual_key,
            unit: 0,
            control: ControlKeys::default(),
        }
    }

    /// How many of 30 lines were shown at each key of `keys`, and at the end.
    fn shown_at(keys: &[u16]) -> Vec<usize> {
        let lines: Vec<String> = (0..30).map(|n| format!("line {n}")).collect();
        let page = Page {
            rows: 10,
            columns: 40,
            kept: 2,
        };
        let count = std::cell::Cell::new(0);
        let mut at = Vec::new();
        let mut keys = keys.iter();
        show(
            &lines,
            page,
            &mut |_| {
                count.set(count.get() + 1);
                Ok(())
            },
            &mut || {
                at.push(count.get());
                keys.next()
                    .map(|&key| pressed(key))
                    .ok_or_else(|| io::Error::other("no key"))
            },
        )
        .unwrap();
        at.push(count.get());
        at
    }

    #[test]
    fn a_full_screen_waits_for_a_key() {
        const SPACE: u16 = 0x20;
        assert_eq!(shown_at(&[key::ESCAPE]), [7, 7]);
        assert_eq!(shown_at(&[SPACE, key::NEXT, key::ESCAPE]), [7, 14, 21, 21]);
        assert_eq!(shown_at(&[key::DOWN, key::DOWN, key::ESCAPE]), [7, 8, 9, 9]);
        assert_eq!(shown_at(&[key::END]), [7, 30]);
    }

    #[test]
    fn a_long_line_takes_as_many_rows_as_it_needs() {
        let mut shown = 0;
        let mut waited = 0;
        let page = Page {
            rows: 6,
            columns: 10,
            kept: 1,
        };
        show(
            &["x".repeat(25), "y".to_string(), "z".to_string()],
            page,
            &mut |_| {
                shown += 1;
                Ok(())
            },
            &mut || {
                waited += 1;
                Ok(pressed(key::DOWN))
            },
        )
        .unwrap();
        assert_eq!((shown, waited), (3, 1));
    }

    #[test]
    fn ctrl_c_stops_and_c_alone_does_not() {
        let mut ctrl_c = pressed(0x43);
        assert_eq!(told_by(ctrl_c), Go::Row);
        ctrl_c.control.left_ctrl = true;
        assert_eq!(told_by(ctrl_c), Go::Stop);
    }
}
