//! A plugin's own window (API 17, ADR-0038): the cells its plugin drew, in their colours - 24 bits, the
//! console's 16 as FAR numbers them, or the plugin's colour roles as the theme gives them (else their
//! defaults). Blank until the first frame comes; a frame of another size is drawn from the top left.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};

use super::theme;
use crate::app::plugin_window::PluginWindow;
use crate::plugin_host::plugin_window::{Cell, CellColor, Frame as PluginFrame};

/// FAR's 16 colours in its order (`palette.hpp`), as the theme names them.
const FAR_COLORS: [&str; 16] = [
    "black",
    "blue",
    "green",
    "cyan",
    "red",
    "magenta",
    "brown",
    "lightgray",
    "darkgray",
    "lightblue",
    "lightgreen",
    "lightcyan",
    "lightred",
    "lightmagenta",
    "yellow",
    "white",
];

/// Draws the window in `area`; where its cursor stands.
pub fn draw(
    frame: &mut Frame,
    area: Rect,
    window: &PluginWindow,
    roles: Option<&[(String, String)]>,
) -> Option<Position> {
    let buffer = frame.buffer_mut();
    let blank = Style::new().bg(Color::Black);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            if let Some(cell) = buffer.cell_mut((x, y)) {
                cell.set_symbol(" ").set_style(blank);
            }
        }
    }
    let shown = window.frame.as_ref()?;
    draw_cells(buffer, area, shown, (&window.plugin, roles.unwrap_or(&[])));
    let (x, y) = window.cursor?;
    (x < area.width && y < area.height).then(|| Position::new(area.x + x, area.y + y))
}

/// A plugin's frame drawn in `area` from its top left (the quick view's too), its colour roles the
/// plugin's as the theme gives them.
pub(super) fn draw_cells(
    buffer: &mut Buffer,
    area: Rect,
    shown: &PluginFrame,
    (plugin, roles): (&str, &[(String, String)]),
) {
    let roles = Roles::new(plugin, roles);
    let width = shown.width.min(area.width);
    let height = shown.height.min(area.height);
    for y in 0..height {
        let mut skip = false;
        for x in 0..width {
            let cell = shown.cell(x, y);
            if std::mem::take(&mut skip) {
                continue;
            }
            let mut text = [0u8; 4];
            let symbol = cell.ch.encode_utf8(&mut text);
            skip = unicode_width::UnicodeWidthStr::width(&*symbol) > 1;
            if let Some(target) = buffer.cell_mut((area.x + x, area.y + y)) {
                target.set_symbol(symbol).set_style(roles.style(&cell));
            }
        }
    }
}

/// A plugin's colour roles as the theme in use gives them.
struct Roles {
    styles: Vec<Style>,
}

impl Roles {
    fn new(plugin: &str, roles: &[(String, String)]) -> Self {
        let styles = roles
            .iter()
            .map(|(name, default)| {
                theme::plugin_style(plugin, name)
                    .or_else(|| theme::parse_style(default))
                    .unwrap_or_default()
            })
            .collect();
        Self { styles }
    }

    fn style(&self, cell: &Cell) -> Style {
        let mut style = Style::new();
        if let Some(fg) = self.color(cell.fg, true) {
            style = style.fg(fg);
        }
        if let Some(bg) = self.color(cell.bg, false) {
            style = style.bg(bg);
        }
        let mut modifier = Modifier::empty();
        modifier.set(Modifier::BOLD, cell.bold);
        modifier.set(Modifier::UNDERLINED, cell.underline);
        modifier.set(Modifier::REVERSED, cell.reverse);
        style.add_modifier(modifier)
    }

    fn color(&self, color: CellColor, foreground: bool) -> Option<Color> {
        match color {
            CellColor::Rgb(red, green, blue) => Some(Color::Rgb(red, green, blue)),
            CellColor::Index(index) => FAR_COLORS
                .get(usize::from(index))
                .and_then(|name| theme::parse_color_name(name)),
            CellColor::Role(index) => {
                let style = self.styles.get(index)?;
                if foreground { style.fg } else { style.bg }
            }
        }
    }
}

#[cfg(test)]
#[path = "plugin_window_tests.rs"]
mod tests;
