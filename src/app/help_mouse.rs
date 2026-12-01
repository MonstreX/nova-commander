//! The help's mouse (FAR's `Help::ProcessMouse`): the wheel scrolls (three lines, one with Alt), a
//! click on a link chooses it and its release on it follows it, the scroll bar's arrows scroll and a
//! click on the bar puts the text there, a double click on the title or the fixed lines zooms (F5),
//! a click outside the window closes it. Its dialog in front takes no mouse.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::HelpWindow;
use super::keys::WHEEL_LINES;
use crate::app::console_input::{Mouse, MouseAction};
use crate::app::{App, Overlay};

/// Where a cell of the screen is in the window.
enum Spot {
    Outside,
    /// The right frame's scroll bar at this row of the body.
    Bar(usize),
    /// The title or the fixed lines.
    Header,
    /// A line of the page and a column of the canvas.
    Text(usize, usize),
    Frame,
}

fn spot(window: &HelpWindow, mouse: &Mouse) -> Spot {
    let frame = window.frame;
    let (column, row) = (mouse.column, mouse.row);
    if column < frame.x
        || row < frame.y
        || column >= frame.x + frame.width
        || row >= frame.y + frame.height
    {
        return Spot::Outside;
    }
    let header = window.header_height();
    let inner_row = usize::from(row - frame.y);
    if column + 1 == frame.x + frame.width {
        return match inner_row.checked_sub(1 + header) {
            Some(at) if at < window.body_height() => Spot::Bar(at),
            _ => Spot::Frame,
        };
    }
    if inner_row == 0 || inner_row > header + window.body_height() || column == frame.x {
        return match inner_row <= header {
            true => Spot::Header,
            false => Spot::Frame,
        };
    }
    let canvas_column = usize::from(column - frame.x - 1);
    let line = inner_row - 1;
    if line < window.page.fixed {
        return Spot::Text(line, canvas_column);
    }
    if line < header {
        return Spot::Header;
    }
    Spot::Text(
        window.page.fixed + window.place.top + line - header,
        canvas_column,
    )
}

/// The link at a line's column.
fn link_at(window: &HelpWindow, line: usize, column: usize) -> Option<usize> {
    (window.links.iter())
        .position(|link| link.row == line && (link.start..link.end).contains(&column))
}

/// A click on the scroll bar: its arrows a line, elsewhere FAR's place there (its share of the
/// lines below the fixed ones).
fn bar_click(window: &mut HelpWindow, at: usize) {
    let body = window.body_height();
    match at {
        0 => window.scroll_to(window.place.top.saturating_sub(1), true),
        at if at + 1 == body => window.scroll_to(window.place.top + 1, false),
        at => {
            let range = window.max_top() + 1;
            let top = at.saturating_sub(1) * range / body.saturating_sub(2).max(1);
            window.scroll_to(top, false);
        }
    }
}

impl App {
    /// The wheel: three lines a notch (one with Alt), as Up and Down.
    fn help_wheel(&mut self, window: &mut HelpWindow, notches: i32, modifiers: KeyModifiers) {
        let lines = match modifiers.contains(KeyModifiers::ALT) {
            true => 1,
            false => WHEEL_LINES,
        };
        let code = if notches > 0 {
            KeyCode::Up
        } else {
            KeyCode::Down
        };
        for _ in 0..lines * usize::try_from(notches.unsigned_abs()).unwrap_or(0) {
            self.help_window_key(window, KeyEvent::new(code, KeyModifiers::NONE));
        }
    }

    /// A mouse record over the help; true when the screen may have changed.
    pub(in crate::app) fn help_mouse(&mut self, mouse: &Mouse) -> bool {
        if !matches!(self.overlay, Some(Overlay::Help(_))) {
            return false;
        }
        let Some(Overlay::Help(mut window)) = self.overlay.take() else {
            return false;
        };
        let open = window.message.is_some()
            || window.search.is_some()
            || self.help_click(&mut window, mouse);
        match open {
            true => {
                self.overlay = Some(Overlay::Help(window));
                self.read_help_link();
            }
            false => self.close_help(*window),
        }
        true
    }

    /// False when the click closes the window.
    fn help_click(&mut self, window: &mut HelpWindow, mouse: &Mouse) -> bool {
        if let MouseAction::Wheel(notches) = mouse.action {
            self.help_wheel(window, notches, mouse.modifiers);
            return true;
        }
        // FAR's `Help::ProcessMouse`: the middle button is Enter, wherever it is pressed (R1v D8).
        let button = matches!(mouse.action, MouseAction::Button | MouseAction::DoubleClick);
        if mouse.pressed.middle && button {
            self.follow_help_link(window);
            return true;
        }
        let press = mouse.pressed.left || mouse.pressed.right;
        match (spot(window, mouse), mouse.action) {
            (Spot::Outside, MouseAction::Button | MouseAction::DoubleClick) if press => false,
            (Spot::Header, MouseAction::DoubleClick) if mouse.pressed.left => {
                self.help_window_key(window, KeyEvent::new(KeyCode::F(5), KeyModifiers::NONE))
            }
            (Spot::Bar(at), _) if mouse.pressed.left => {
                bar_click(window, at);
                true
            }
            (Spot::Text(line, column), _) if press => {
                window.pressed_link = link_at(window, line, column);
                if window.pressed_link.is_some() {
                    window.place.selected = window.pressed_link;
                }
                true
            }
            (Spot::Text(line, column), MouseAction::Button) if !mouse.buttons.any() => {
                let released = link_at(window, line, column);
                if released.is_some() && released == window.pressed_link.take() {
                    self.follow_help_link(window);
                }
                true
            }
            _ => {
                if !mouse.buttons.any() {
                    window.pressed_link = None;
                }
                true
            }
        }
    }
}
