//! The picture in the terminal's real pixels (API 18, ADR-0038 §7): the mode the window draws by (the
//! display setting and what the program found), the view's area then in the terminal's pixels (100%:
//! a picture pixel a screen pixel), and the pixels of the cells the picture covers, RGBA, transparent
//! around it.

use std::hash::{DefaultHasher, Hash, Hasher};

use nc_plugin_sdk::{Graphics, Picture, Protocol};

use crate::config::Display;
use crate::decode::Frame;
use crate::render::{Placing, sample_rgba_at};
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
    /// U10d: the whole monitor of `size` pixels in the program's window over it, a cell `cell` of them
    /// (about: the mouse's cells told in its pixels).
    Screen { size: (u32, u32), cell: (u32, u32) },
}

impl Mode {
    /// The mode of `display` on a frame of `graphics`; with `screen` (the frame's cells) the whole
    /// monitor where the program shows a picture over it.
    pub fn of(display: Display, graphics: Option<Graphics>, screen: Option<(u16, u16)>) -> Self {
        let Some(graphics) = graphics else {
            return Self::Cells;
        };
        if let (Some(size), Some((cols, rows))) = (graphics.screen, screen) {
            let cell = (
                size.0 / u32::from(cols.max(1)),
                size.1 / u32::from(rows.max(1)),
            );
            return Self::Screen {
                size,
                cell: (cell.0.max(1), cell.1.max(1)),
            };
        }
        if graphics.cell.0 == 0 || graphics.cell.1 == 0 {
            return Self::Cells;
        }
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
            Self::Pixels { cell, .. } | Self::Screen { cell, .. } => cell,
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
            Self::Screen { .. }
            | Self::Pixels {
                shown: Protocol::Screen,
                ..
            } => "screen",
        }
    }
}

/// `frame` drawn by `view` over the whole monitor of `size` pixels (U10d): every pixel of it, black
/// around the picture; none past the program's most.
pub fn screen(frame: &Frame, view: &View, size: (u32, u32), cells: (u16, u16)) -> Option<Picture> {
    let count = usize::try_from(u64::from(size.0) * u64::from(size.1) * 4).ok()?;
    if count == 0 || count > SCREEN_MOST {
        return None;
    }
    let placing = Placing::of(frame, view);
    let pixels = made_by_rows(size, &|x, y| {
        sample_rgba_at(frame, placing, x, y).unwrap_or([0, 0, 0, 255])
    });
    Some(Picture {
        at: (0, 0),
        cells,
        size,
        pixels,
        key: 0,
        protocol: Some(Protocol::Screen),
    })
}

/// `size`'s RGBA pixels, each `pixel(x, y)`, made by the processor's cores at once (U11b: one core took
/// a tenth of a second for a window's picture), a band of rows each.
pub fn made_by_rows(size: (u32, u32), pixel: &(dyn Fn(u32, u32) -> [u8; 4] + Sync)) -> Vec<u8> {
    let row = usize::try_from(size.0).unwrap_or(0) * 4;
    let rows = usize::try_from(size.1).unwrap_or(0);
    let mut pixels = vec![0; row * rows];
    if pixels.is_empty() {
        return pixels;
    }
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let band = rows.div_ceil(cores.clamp(1, rows));
    std::thread::scope(|scope| {
        for (at, chunk) in pixels.chunks_mut(row * band).enumerate() {
            scope.spawn(move || {
                for (line, out) in chunk.chunks_exact_mut(row).enumerate() {
                    let y = u32::try_from(at * band + line).unwrap_or(u32::MAX);
                    for (x, out) in (0..).zip(out.as_chunks_mut::<4>().0) {
                        *out = pixel(x, y);
                    }
                }
            });
        }
    });
    pixels
}

/// The most bytes a monitor's picture takes (the program's own most: 2^26 pixels).
const SCREEN_MOST: usize = 1 << 28;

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
    usize::try_from(u64::from(size.0) * u64::from(size.1) * 4).ok()?;
    let pixels = made_by_rows(size, &|x, y| {
        sample_rgba_at(frame, placing, origin.0 + x, origin.1 + y).unwrap_or([0; 4])
    });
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
