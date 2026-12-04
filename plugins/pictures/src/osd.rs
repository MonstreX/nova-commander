//! What the templates tell about the picture shown (PictureView's OSD): its facts gathered, the title
//! line printed, the quick view's three lines under the picture - the first on the line above them in
//! the first line's colour, `$` first centring a line and `#` putting it to the right
//! (`QViewRepaint`).

use std::path::Path;

use nc_plugin_sdk::{Color, Frame as Cells, Style};

use crate::loader::State;
use crate::render::{QUICK_FIRST, QUICK_FRAME, QUICK_TEXT};
use crate::template::{self, Facts};

/// The facts of the picture at `path` in `state`, drawn at `zoom` percent; `head` the size and bits its
/// file's head told while it decodes.
pub fn facts_of(path: &Path, state: &State, zoom: u32, head: Option<((u32, u32), u16)>) -> Facts {
    let name = (path.file_name()).map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let folder = path.parent().map_or_else(String::new, |folder| {
        let mut text = folder.to_string_lossy().into_owned();
        if !text.ends_with(std::path::MAIN_SEPARATOR) {
            text.push(std::path::MAIN_SEPARATOR);
        }
        text
    });
    let mut facts = Facts {
        decoding: matches!(state, State::Loading(..)),
        name,
        folder,
        zoom,
        pages: 1,
        ..Facts::default()
    };
    if let Some(((width, height), bits)) = head {
        (facts.width, facts.height, facts.bits) = (width, height, bits);
    }
    if let Some(picture) = state.picture() {
        facts.width = picture.width();
        facts.height = picture.height();
        facts.bits = picture.bits;
        facts.format.clone_from(&picture.format);
        facts.millis = picture.millis;
        facts.page = picture.page;
        facts.animated = picture.animated();
        facts.pages = if facts.animated {
            picture.frames.len()
        } else {
            picture.pages
        };
    }
    facts
}

/// How many rows the quick view's lines take under the picture: none in an area too low.
pub fn quick_rows(height: u16) -> u16 {
    if height > 6 { 2 } else { 0 }
}

/// A line's text and its column in `width` cells: `$` first centres it, `#` puts it to the right.
pub fn placed(line: &str, facts: &Facts, width: u16) -> (String, u16) {
    let (how, template) = match line.chars().next() {
        Some(mark @ ('$' | '#')) => (Some(mark), &line[1..]),
        _ => (None, line),
    };
    let text: String = template::print(template, facts)
        .chars()
        .take(usize::from(width))
        .collect();
    let length = u16::try_from(text.chars().count()).unwrap_or(width);
    let x = match how {
        Some('$') => width.saturating_sub(length) / 2,
        Some(_) => width.saturating_sub(length),
        None => 0,
    };
    (text, x)
}

/// The quick view's lines in the bottom rows of `cells`: the first on a line across, the second at the
/// left of the last row, the third at its right.
pub fn draw_quick(cells: &mut Cells<'_>, lines: &[String; 3], facts: &Facts) {
    let rows = quick_rows(cells.height);
    if rows == 0 {
        return;
    }
    let style = |role: usize| Style::new(Color::Role(role), Color::Role(role));
    let width = cells.width;
    let (top, bottom) = (cells.height - 2, cells.height - 1);
    cells.fill((0, top), (width, 1), '\u{2500}', style(QUICK_FRAME));
    cells.fill((0, bottom), (width, 1), ' ', style(QUICK_TEXT));
    for (line, (row, role)) in lines.iter().zip([
        (top, QUICK_FIRST),
        (bottom, QUICK_TEXT),
        (bottom, QUICK_TEXT),
    ]) {
        let (text, x) = placed(line, facts, width);
        if !text.is_empty() {
            cells.text(x, row, &text, style(role));
        }
    }
}

/// `text` in the middle of `cells` in grey on the background ("Decoding...", an error).
pub fn draw_centered(cells: &mut Cells<'_>, text: &str) {
    let style = Style::new(Color::Index(7), Color::Role(crate::render::BACKGROUND));
    let width = u16::try_from(text.chars().count()).unwrap_or(u16::MAX);
    let x = cells.width.saturating_sub(width) / 2;
    cells.text(x, cells.height / 2, text, style);
}

#[cfg(test)]
#[path = "osd_tests.rs"]
mod tests;
