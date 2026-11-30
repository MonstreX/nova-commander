//! xterm's mouse reports as the console's mouse records (far2l's `AddPendingMouseEvent`): the buttons
//! held are kept between reports, a second press of a button soon enough on the same cell is a double
//! click, the wheel goes by notches.

use std::time::{Duration, Instant};

use crate::platform::input::{ControlKeys, MouseButtons, MouseKind, MouseRecord};

/// One report: xterm's button code, the cell (from 0), whether it is SGR's release (`m`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub code: u32,
    pub column: u16,
    pub row: u16,
    pub release: bool,
}

/// The code's bits: the modifiers, a move, the wheel, the buttons past the third.
const SHIFT: u32 = 4;
const ALT: u32 = 8;
const CTRL: u32 = 16;
const MOTION: u32 = 32;
const WHEEL: u32 = 64;
const EXTRA: u32 = 128;
/// The button bits saying none (X10's release, a move with no button held).
const NO_BUTTON: u32 = 3;
/// A notch of the wheel (`WHEEL_DELTA`).
const NOTCH: i16 = 120;

/// The buttons held and the last press, for the next report.
#[derive(Debug, Clone)]
pub struct Mouse {
    buttons: MouseButtons,
    /// The button, the time and the cell of the last press that was not a double click.
    last_press: Option<(u32, Instant, u16, u16)>,
    double_click: Duration,
}

impl Mouse {
    pub fn new(double_click: Duration) -> Self {
        Self {
            buttons: MouseButtons::default(),
            last_press: None,
            double_click,
        }
    }

    /// The record of `report` at `now`; `None` for the buttons past the third.
    pub fn record(&mut self, report: Report, now: Instant) -> Option<MouseRecord> {
        let code = report.code;
        if code & EXTRA != 0 {
            return None;
        }
        let button = code & 3;
        let kind = if code & WHEEL != 0 {
            match button {
                0 => MouseKind::Wheel(NOTCH),
                1 => MouseKind::Wheel(-NOTCH),
                2 => MouseKind::HorizontalWheel(-NOTCH),
                _ => MouseKind::HorizontalWheel(NOTCH),
            }
        } else if code & MOTION != 0 {
            if button == NO_BUTTON {
                self.buttons = MouseButtons::default();
            } else {
                set(&mut self.buttons, button, true);
            }
            MouseKind::Moved
        } else if report.release || button == NO_BUTTON {
            if button == NO_BUTTON {
                self.buttons = MouseButtons::default();
            } else {
                set(&mut self.buttons, button, false);
            }
            MouseKind::Button
        } else {
            set(&mut self.buttons, button, true);
            self.press(button, report, now)
        };
        Some(MouseRecord {
            column: report.column,
            row: report.row,
            buttons: self.buttons,
            control: ControlKeys {
                shift: code & SHIFT != 0,
                left_alt: code & ALT != 0,
                left_ctrl: code & CTRL != 0,
                ..ControlKeys::default()
            },
            kind,
        })
    }

    /// A press: a double click when the same button went down on the same cell within the system's
    /// time (a third press starts again).
    fn press(&mut self, button: u32, report: Report, now: Instant) -> MouseKind {
        let double = self.last_press.is_some_and(|(last, at, column, row)| {
            last == button
                && (column, row) == (report.column, report.row)
                && now.saturating_duration_since(at) <= self.double_click
        });
        if double {
            self.last_press = None;
            MouseKind::DoubleClick
        } else {
            self.last_press = Some((button, now, report.column, report.row));
            MouseKind::Button
        }
    }
}

fn set(buttons: &mut MouseButtons, button: u32, held: bool) {
    match button {
        0 => buttons.left = held,
        1 => buttons.middle = held,
        _ => buttons.right = held,
    }
}
