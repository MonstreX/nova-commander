//! The windows of results (Integrity Checker's `DisplayHashListOnScreen`, `DisplayValidationResults`): a
//! list as wide and as high as its lines and the screen let it, Close and "To Clipboard", which puts
//! its lines on the clipboard.

use nc_plugin_sdk::{Dialog, DialogItem, Host, msg};

use crate::list::Entry;

/// A list box's least size (Integrity Checker's `RectSize(54, 15)`).
const LEAST: (usize, usize) = (54, 15);

/// An entry as the screen shows it (`FileHashInfo::ToString`): SFV's `name sum`, else `sum *name`.
pub fn shown(entry: &Entry) -> String {
    entry.line(false)
}

/// The list's columns and rows for `lines` on a screen `columns` x `rows` (`FindBestListBoxSize`): as
/// wide as the longest line and as high as their count, at least [`LEAST`], within the screen.
pub fn list_size(lines: &[String], (columns, rows): (usize, usize)) -> (usize, usize) {
    // The longest line inside the list's frame and its margins.
    let widest = lines.iter().map(|line| line.chars().count() + 4).max();
    let width = widest
        .unwrap_or(0)
        .max(LEAST.0)
        .min(columns.saturating_sub(12).max(20));
    let height = lines.len().max(LEAST.1).min(rows.saturating_sub(8).max(3));
    (width, height)
}

/// The lines joined as the clipboard takes them.
pub fn clipboard_text(lines: &[String]) -> String {
    let end = if cfg!(windows) { "\r\n" } else { "\n" };
    lines.join(end)
}

/// `lines` in a window titled `title`; "To Clipboard" copies them.
pub fn show_lines(host: &Host, title: &str, lines: &[String]) {
    let screen = host.screen().map_or((80, 25), |screen| {
        (
            usize::try_from(screen.columns).unwrap_or(80),
            usize::try_from(screen.rows).unwrap_or(25),
        )
    });
    let (width, height) = list_size(lines, screen);
    let shown: Vec<&str> = lines.iter().map(String::as_str).collect();
    let items = vec![
        DialogItem::list_box("", &shown, 0)
            .width(u32::try_from(width).unwrap_or(54))
            .height(u32::try_from(height).unwrap_or(15))
            .no_close(),
        DialogItem::separator(),
        DialogItem::button(msg!(Close, "Close").text()).default_button(),
        DialogItem::button(msg!(ToClipboard, "To Clipboard").text()).same_row(),
    ];
    let closed = host.dialog(&Dialog::new(title, items));
    if closed.button == Some(3) {
        let _ = host.set_clipboard(&clipboard_text(lines));
    }
}

/// The sums on the screen (Generate's "Display").
pub fn show_list(host: &Host, entries: &[Entry]) {
    let lines: Vec<String> = entries.iter().map(shown).collect();
    show_lines(
        host,
        msg!(CalcComplete, "Calculation complete").text(),
        &lines,
    );
}

#[cfg(test)]
#[path = "results_tests.rs"]
mod tests;
