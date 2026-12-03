//! The picture in the terminal's real pixels (API 18, ADR-0038 §7): the mode the window draws by (the
//! display setting and what the program found), the view's area then in the terminal's pixels (100%:
//! a picture pixel a screen pixel), and the pixels of the cells the picture covers, RGBA, transparent
//! around it.

use std::hash::{DefaultHasher, Hash, Hasher};

use nc_plugin_sdk::{Graphics, Picture, Protocol};

use crate::config::Display;
use crate::decode::Frame;
use crate::render::{Placing, sample_at};
use crate::view::View;

/// What the window draws the picture by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Two pixels a cell, upper half blocks.
    Cells,
    /// A cell of `cell` pixels, by `protocol` (none: the one found), `shown` the one drawn.
    Pixels {
        cell: (u32, u32),
        protocol: Option<Protocol>,
        shown: Protocol,
    },
}

impl Mode {
    /// The mode of `display` on a frame of `graphics`.
    pub fn of(display: Display, graphics: Option<Graphics>) -> Self {
        let Some(graphics) = graphics else {
            return Self::Cells;
        };
        let protocol = match display {
            Display::Cells => return Self::Cells,
            Display::Auto => None,
            Display::Sixel => Some(Protocol::Sixel),
            Display::Kitty => Some(Protocol::Kitty),
            Display::Window => Some(Protocol::Window),
        };
        match protocol.or(graphics.found) {
            Some(shown) => Self::Pixels {
                cell: graphics.cell,
                protocol,
                shown,
            },
            None => Self::Cells,
        }
    }

    /// The view's pixels a cell is.
    pub fn scale(self) -> (u32, u32) {
        match self {
            Self::Cells => (1, 2),
            Self::Pixels { cell, .. } => cell,
        }
    }

    /// The display's name in the templates (`\R`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Cells => "cells",
            Self::Pixels {
                shown: Protocol::Sixel,
                ..
            } => "sixel",
            Self::Pixels {
                shown: Protocol::Kitty,
                ..
            } => "kitty",
            Self::Pixels {
                shown: Protocol::Window,
                ..
            } => "window",
        }
    }
}

/// A key of `parts`, the same while they are.
pub fn key_of(parts: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    parts.hash(&mut hasher);
    hasher.finish()
}

/// The cells from `start` over `length` pixels in cells of `step` pixels, at most `cells` of them:
/// the first and the one past the last; none when it covers none.
fn span(start: f64, length: f64, step: u32, cells: u16) -> Option<(u16, u16)> {
    let step = f64::from(step.max(1));
    let last = f64::from(cells);
    let first = (start.max(0.0) / step).floor().min(last);
    let end = ((start + length) / step).ceil().clamp(0.0, last);
    // Both within 0..=cells by the clamps.
    (first < end).then_some((first as u16, end as u16))
}

/// `frame` drawn by `view` in pixels of `cell` over an area `width` cells wide and `rows` high from row
/// `top`: the cells it covers and their pixels; none when it covers none.
pub fn picture(
    frame: &Frame,
    view: &View,
    cell: (u32, u32),
    (width, rows): (u16, u16),
    top: u16,
) -> Option<Picture> {
    let ((left, up), drawn) = view.placed((frame.width, frame.height));
    let (first_column, end_column) = span(left, drawn.0, cell.0, width)?;
    let (first_row, end_row) = span(up, drawn.1, cell.1, rows)?;
    let cells = (end_column - first_column, end_row - first_row);
    let size = (u32::from(cells.0) * cell.0, u32::from(cells.1) * cell.1);
    let origin = (
        u32::from(first_column) * cell.0,
        u32::from(first_row) * cell.1,
    );
    let placing = Placing::of(frame, view);
    let count = usize::try_from(u64::from(size.0) * u64::from(size.1) * 4).ok()?;
    let mut pixels = Vec::with_capacity(count);
    for y in 0..size.1 {
        for x in 0..size.0 {
            match sample_at(frame, placing, origin.0 + x, origin.1 + y) {
                Some([red, green, blue]) => pixels.extend([red, green, blue, 255]),
                None => pixels.extend([0, 0, 0, 0]),
            }
        }
    }
    Some(Picture {
        at: (first_column, top + first_row),
        cells,
        size,
        pixels,
        key: 0,
        protocol: None,
    })
}

#[cfg(test)]
#[path = "pixels_tests.rs"]
mod tests;
