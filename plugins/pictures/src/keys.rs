//! PictureView's keys in its window (`DMSG_KEYBOARD`): what each does.

use crate::files::Go;

/// What a key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Esc, F10, F3, Enter, Alt+F4.
    Close,
    /// The arrows: the picture moved the other way (`dx`, `dy`).
    Scroll(i32, i32),
    /// Grey + / Grey -, `+` / `-`: the next zoom level.
    Zoom(bool),
    /// Grey /, `/`: automatic zoom or 100%.
    Auto,
    /// Grey *, `*`: Fit, Fill, 100% in turn.
    Cycle,
    /// Ctrl+Grey *: 100%.
    Hundred,
    /// Shift+Grey *: Fit.
    Fit,
    /// Alt+Grey *: Fill.
    Fill,
    /// To the next, the previous, the first or the last picture; with Ctrl (`true`) the page instead.
    Go(Go, bool),
    /// Space: the next picture, the one shown marked before when marking by Space; Ctrl the next page.
    Space(bool),
    /// Ins marks the file, Del unmarks it.
    Mark(bool),
    /// A digit of the page to go to (Enter goes).
    Digit(usize),
    /// F: full screen or the title line.
    FullScreen,
    /// F5: decoded again.
    Reload,
    /// Ctrl+C, Ctrl+Ins: the picture on the clipboard (U10b; PictureView has none).
    Copy,
    /// F1.
    Help,
    /// F9, Alt+Shift+F9: the settings.
    Configure,
    /// Not the window's.
    Nothing,
}

/// The key going to another picture (or page), its name without Ctrl.
fn go_of(key: &str) -> Option<Go> {
    Some(match key {
        "PgDn" | "N" | "n" | "]" => Go::Next,
        "PgUp" | "BS" | "B" | "b" | "[" => Go::Previous,
        "Home" | "R" | "r" => Go::First,
        "End" | "E" | "e" => Go::Last,
        _ => return None,
    })
}

/// The zoom's keys.
fn zoom_of(key: &str) -> Option<Act> {
    Some(match key {
        "Add" | "Alt+Add" | "+" => Act::Zoom(true),
        "Subtract" | "Alt+Subtract" | "-" => Act::Zoom(false),
        "Divide" | "/" => Act::Auto,
        "Multiply" | "*" => Act::Cycle,
        "Ctrl+Multiply" | "Ctrl+*" => Act::Hundred,
        "Shift+Multiply" => Act::Fit,
        "Alt+Multiply" | "Alt+*" => Act::Fill,
        _ => return None,
    })
}

/// What the key named `key` (a dialog's name, the keypad's as FAR's `Add`, `Multiply`) does.
pub fn act(key: &str) -> Act {
    if let Some(act) = zoom_of(key) {
        return act;
    }
    let (ctrl, base) = key
        .strip_prefix("Ctrl+")
        .map_or((false, key), |base| (true, base));
    if let Some(go) = go_of(base) {
        return Act::Go(go, ctrl);
    }
    if base == "Space" {
        return Act::Space(ctrl);
    }
    if let Some(digit) = key.parse::<usize>().ok().filter(|_| key.len() == 1) {
        return Act::Digit(digit);
    }
    match key {
        "Esc" | "F10" | "F3" | "Enter" | "NumEnter" | "Alt+F4" => Act::Close,
        "Left" | "Alt+Left" => Act::Scroll(-1, 0),
        "Right" | "Alt+Right" => Act::Scroll(1, 0),
        "Up" | "Alt+Up" => Act::Scroll(0, -1),
        "Down" | "Alt+Down" => Act::Scroll(0, 1),
        "Ins" => Act::Mark(true),
        "Del" => Act::Mark(false),
        "F" | "f" => Act::FullScreen,
        "F5" => Act::Reload,
        "Ctrl+Ins" | "Ctrl+C" => Act::Copy,
        "F1" => Act::Help,
        "F9" | "Alt+Shift+F9" => Act::Configure,
        _ => Act::Nothing,
    }
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
