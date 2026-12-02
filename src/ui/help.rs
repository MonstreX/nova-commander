//! The help's window (ADR-0034; FAR's `Help::DisplayObject`, `FastShow`, `DrawWindowFrame`,
//! `OutString`): a double frame with " Help - Name " on it, the topic's fixed lines at the top and a
//! line under them, the scrolled lines below, the scroll bar on the right frame, the chosen link in
//! its own colour; the shadow and the help's key bar unless it fills the screen. Its search dialog
//! and its message over it.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Block, BorderType, Borders, Widget};

use super::theme::{self, Role};
use super::{dialog, form, keybar, vmenu};
use crate::app::App;
use crate::app::help::HelpWindow;
use crate::help::{Row, Style as Kind};
use crate::lang::msg;

/// A help file's `\hh` colour: the console's colour `index` (FAR's order: black, blue, green,
/// cyan, red, magenta, brown, light gray, then the bright ones).
fn console_color(index: u8) -> ratatui::style::Color {
    use ratatui::style::Color;
    const COLORS: [Color; 16] = [
        Color::Black,
        Color::Blue,
        Color::Green,
        Color::Cyan,
        Color::Red,
        Color::Magenta,
        Color::Yellow,
        Color::Gray,
        Color::DarkGray,
        Color::LightBlue,
        Color::LightGreen,
        Color::LightCyan,
        Color::LightRed,
        Color::LightMagenta,
        Color::LightYellow,
        Color::White,
    ];
    COLORS[usize::from(index & 15)]
}

/// The window, its dialog over it; the cursor's place in that dialog.
pub fn draw(frame: &mut Frame, full: Rect, app: &App, window: &HelpWindow) -> Option<Position> {
    if window.shown {
        draw_window(frame, full, window);
        if !window.full_screen && app.layout.show_key_bar && full.height > 0 {
            let bar = Rect::new(full.x, full.bottom() - 1, full.width, 1);
            keybar::draw(frame, bar, &keybar::help_labels(app.held));
        }
    }
    let mut cursor = None;
    if let Some(search) = &window.search {
        cursor = form::draw(frame, full, search).0;
    }
    if let Some(message) = &window.message {
        cursor = dialog::draw(frame, full, message).cursor;
    }
    cursor
}

fn draw_window(frame: &mut Frame, full: Rect, window: &HelpWindow) {
    let rect = Rect::new(
        window.frame.x,
        window.frame.y,
        window.frame.width,
        window.frame.height,
    )
    .intersection(full);
    if rect.width < 3 || rect.height < 3 {
        return;
    }
    let base = theme::style(Role::Help);
    let buffer = frame.buffer_mut();
    // FAR's `SetScreen(m_Where, L' ', COL_HELPTEXT)`: what is under the window goes.
    ratatui::widgets::Clear.render(rect, buffer);
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .style(base)
        .render(rect, buffer);
    draw_title(buffer, rect, window);
    let canvas = Rect::new(rect.x + 1, rect.y + 1, rect.width - 2, rect.height - 2);
    let fixed = window.page.fixed;
    for (index, row) in window.rows.iter().take(fixed).enumerate() {
        let y = canvas.y + to_u16(index);
        if y < canvas.bottom() {
            draw_row(buffer, canvas, y, row, (index, window));
        }
    }
    let header = to_u16(window.header_height());
    if fixed > 0 && rect.y + header < rect.bottom() - 1 {
        // FAR's `DrawLine(ObjWidth(), h1_to_v2)`: the single line meeting the double frame.
        let line = format!("╟{}╢", "─".repeat(usize::from(rect.width - 2)));
        buffer.set_string(rect.x, rect.y + header, line, base);
    }
    let body = window.body_height();
    for line in 0..body {
        let index = fixed + window.place.top + line;
        let y = canvas.y + header + to_u16(line);
        if let Some(row) = window.rows.get(index)
            && y < canvas.bottom()
        {
            draw_row(buffer, canvas, y, row, (index, window));
        }
    }
    let count = window.page.lines.len().saturating_sub(fixed);
    if body >= 2 && count > body {
        let style = theme::style(Role::HelpScrollbar);
        let marks = form::scroll_bar(body, window.place.top, window.place.top + body, count);
        for (row, ch) in marks.into_iter().enumerate() {
            let y = rect.y + 1 + header + to_u16(row);
            buffer.set_string(rect.right() - 1, y, ch.to_string(), style);
        }
    }
    if !window.full_screen {
        vmenu::draw_shadow(buffer, rect, full);
    }
}

/// FAR's " Help - Far ", cut to the frame and centred on it.
fn draw_title(buffer: &mut Buffer, rect: Rect, window: &HelpWindow) {
    let title = format!("{} - {}", msg!(HelpTitle, "Help"), window.name);
    let room = usize::from(rect.width).saturating_sub(4);
    let title: String = title.chars().take(room).collect();
    let title = format!(" {title} ");
    let width = to_u16(title.chars().count());
    let x = rect.x + rect.width.saturating_sub(width) / 2;
    buffer.set_string(x, rect.y, title, theme::style(Role::HelpTitle));
}

/// A laid-out line at row `y` of the canvas, its pieces in their colours; `index` its line, for the
/// chosen link.
fn draw_row(
    buffer: &mut Buffer,
    canvas: Rect,
    y: u16,
    row: &Row,
    (index, window): (usize, &HelpWindow),
) {
    let chosen = (window.place.selected)
        .and_then(|at| window.links.get(at))
        .filter(|link| link.row == index);
    let mut column = row.x;
    for span in &row.spans {
        let style = match span.style {
            Kind::Text => theme::style(Role::Help),
            Kind::Highlight => theme::style(Role::HelpHighlight),
            Kind::Link if chosen.is_some_and(|link| link.start == column) => {
                theme::style(Role::HelpTopicSelected)
            }
            Kind::Link => theme::style(Role::HelpTopic),
            Kind::Color(color) => Style::new()
                .fg(console_color(color & 15))
                .bg(console_color(color >> 4)),
        };
        let len = span.text.chars().count();
        let room = usize::from(canvas.width).saturating_sub(column);
        if room > 0 {
            let text: String = span.text.chars().take(room).collect();
            buffer.set_string(canvas.x + to_u16(column), y, text, style);
        }
        column += len;
    }
}

fn to_u16(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

#[cfg(test)]
#[path = "help_tests.rs"]
mod tests;
