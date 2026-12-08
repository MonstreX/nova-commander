//! The updater's window (the owner 2026-12-04: the release's notes were cut off, its link could be read
//! but not followed): the head, the report before an update, the notes in a list the focus goes into
//! (Tab, the mouse) and scrolls through, the release page's address in a read-only line (Ctrl+Ins
//! copies it) and "Open the page" for the browser; Update only when the report's items are all met.

use super::form::{Control, Form, Item, ListBox, ListLine};
use super::line_input::LineInput;
use crate::lang::msg;

/// The window's width at most (the owner's friend 2026-12-08: the notes were cut where the window had
/// room to spare; a wider window reads them in fewer lines).
pub(super) const WIDTH: u16 = 100;

/// The window's width on a screen of `columns`: two columns each side, 40 at least.
fn window_width(columns: u16) -> u16 {
    WIDTH.min(columns.saturating_sub(4)).max(40)
}

/// The columns a text line takes inside the window on a screen of `columns` (from the window's column
/// 5 to 5 before its right side), and a notes' line in its list (less its frames and its mark's
/// column; the scroll bar is on the right frame).
pub(super) fn text_widths(columns: u16) -> (usize, usize) {
    let text = usize::from(window_width(columns) - 10);
    (text, text - 3)
}

/// What the window shows: lines already wrapped to [`text_widths`].
#[derive(Debug, Clone, Default)]
pub(super) struct Shown {
    pub head: Vec<String>,
    /// "Before the update:" and its items (none when the version is the newest).
    pub report: Vec<String>,
    pub notes: Vec<String>,
    pub url: String,
    /// Update offered (a newer release whose requirements are all met).
    pub update: bool,
}

/// The items of the window's buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buttons {
    pub update: Option<usize>,
    pub open: usize,
    pub close: usize,
}

/// The window for `shown` on a screen of `screen` cells.
pub(super) fn form(title: &str, shown: &Shown, screen: (u16, u16)) -> (Form, Buttons) {
    let width = window_width(screen.0);
    let inner = width.saturating_sub(10);
    let mut items = Vec::new();
    let mut y = 2u16;
    for line in shown.head.iter().chain(&shown.report) {
        items.push(Item::new(5, y, Control::Label(line.clone())));
        y += 1;
    }
    if !shown.notes.is_empty() {
        // The rows the screen has left: the link's row, the separator, the buttons and the frames.
        let used = y + 2 + 1 + 1 + 1 + 2;
        let room = screen.1.saturating_sub(used);
        let count = u16::try_from(shown.notes.len()).unwrap_or(u16::MAX);
        let rows = room.clamp(3, 14).min(count.max(1));
        let lines = (shown.notes.iter())
            .map(|line| ListLine::Choice(line.replace('&', "&&")))
            .collect();
        let title = msg!(UpdNotesTitle, "What's new").text();
        let mut list = ListBox::new(title, lines, 0, rows);
        list.no_close = true;
        items.push(Item::new(5, y, Control::ListBox(list)).wide(inner));
        y += rows + 2;
    }
    let label = msg!(UpdPage, "Page:").text();
    let label_width = u16::try_from(label.chars().count()).unwrap_or(10);
    items.push(Item::new(5, y, Control::Label(label.to_string())));
    let mut link = Item::new(
        6 + label_width,
        y,
        Control::Edit(LineInput::with_text(&shown.url)),
    )
    .read_only();
    link.width = inner.saturating_sub(label_width + 1);
    items.push(link);
    y += 1;
    items.push(Item::new(0, y, Control::Separator));
    y += 1;
    let button = |label: &str, default: bool| {
        let label = label.to_string();
        Item::new(0, y, Control::Button { label, default })
    };
    let update = shown.update.then(|| {
        items.push(button(msg!(UpdUpdate, "Update").text(), true));
        items.len() - 1
    });
    items.push(button(msg!(UpdOpenPage, "&Open the page").text(), false));
    let open = items.len() - 1;
    let close = match shown.update {
        true => msg!(Cancel, "Cancel").text(),
        false => msg!(UpdClose, "Close").text(),
    };
    items.push(button(close, update.is_none()));
    let buttons = Buttons {
        update,
        open,
        close: items.len() - 1,
    };
    let mut form = Form::new(title, width, y + 3, items);
    form.focus = update.unwrap_or(buttons.close);
    (form, buttons)
}

#[cfg(test)]
thread_local! {
    /// The pages this test's thread asked the browser for (a test never opens one).
    pub(super) static OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `url` opened by the system's browser, off the UI thread (help's links' way).
pub(super) fn open_page(url: &str) {
    #[cfg(test)]
    OPENED.with(|opened| opened.borrow_mut().push(url.to_string()));
    #[cfg(not(test))]
    {
        let url = url.to_string();
        let _ = std::thread::Builder::new()
            .name("release page".to_string())
            .spawn(move || crate::platform::process::open_url(&url));
    }
}
