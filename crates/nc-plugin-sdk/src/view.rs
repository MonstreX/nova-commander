//! The quick view's call (API 17, ADR-0038 §5): the plugin's `quick_view` on the host's cells, its
//! picture in real pixels handed over where the terminal draws them (API 20, U8b), shared with a
//! window's draw.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::api::{self, NcCell, NcStr};
use crate::panic_text;
use crate::picture::{Graphics, Protocol};
use crate::window::{Frame, Viewed, size};

/// The real pixels a frame may take: a cell of `cell` pixels by the protocol `found`; none without a
/// picture to put them in or a cell.
pub(crate) fn graphics_of(
    cell: (u32, u32),
    found: u32,
    out: *mut api::NcPicture,
    screen: (u32, u32),
) -> Option<Graphics> {
    let cells = cell.0 > 0 && cell.1 > 0;
    let screen = (screen.0 > 0 && screen.1 > 0).then_some(screen);
    (!out.is_null() && (cells || screen.is_some())).then(|| Graphics {
        cell: if cells { cell } else { (0, 0) },
        found: Protocol::of(found).filter(|_| cells),
        screen,
    })
}

/// The frame's picture, if it put one, handed to the host at `out`, its pixels kept in `pixels`.
///
/// # Safety
/// `out` is null or the host's picture, valid through the call.
pub(crate) unsafe fn hand_picture(
    frame: &mut Frame<'_>,
    out: *mut api::NcPicture,
    pixels: &mut Vec<u8>,
) {
    let Some(picture) = frame.picture.take().filter(|_| !out.is_null()) else {
        return;
    };
    *pixels = picture.pixels;
    // SAFETY: the caller's promise; not null.
    let out = unsafe { &mut *out };
    *out = api::NcPicture {
        x: u32::from(picture.at.0),
        y: u32::from(picture.at.1),
        cols: u32::from(picture.cells.0),
        rows: u32::from(picture.cells.1),
        width: picture.size.0,
        height: picture.size.1,
        pixels: pixels.as_ptr(),
        len: pixels.len(),
        key: picture.key,
        protocol: Protocol::code(picture.protocol),
    };
}

pub(crate) unsafe extern "C" fn view<P: crate::Plugin>(
    raw: *mut c_void,
    path: NcStr,
    width: u32,
    height: u32,
    cells: *mut NcCell,
    pixels: *mut api::NcViewPixels,
) -> i32 {
    // SAFETY: the host passes back the state of this table.
    let state = unsafe { crate::state::<P>(raw) };
    // SAFETY: the host's text lives through the call.
    let path = std::path::PathBuf::from(unsafe { path.as_str() });
    let count = usize::try_from(width).unwrap_or(0) * usize::try_from(height).unwrap_or(0);
    if cells.is_null() || count == 0 {
        return api::VIEW_PASS;
    }
    // SAFETY: the host hands `width * height` cells at `cells`, its own, through the call.
    let cells = unsafe { std::slice::from_raw_parts_mut(cells, count) };
    let mut frame = Frame::new(size(width), size(height), cells);
    // SAFETY: the host's, valid through the call when not null.
    let out = match unsafe { pixels.as_ref() } {
        Some(given) => {
            let cell = (given.cell_width, given.cell_height);
            frame.graphics = graphics_of(cell, given.graphics, given.picture, (0, 0));
            given.picture
        }
        None => std::ptr::null_mut(),
    };
    let plugin = &mut state.plugin;
    let viewed = catch_unwind(AssertUnwindSafe(|| plugin.quick_view(&path, &mut frame)));
    if matches!(viewed, Ok(Viewed::Drawn | Viewed::DrawnMore)) {
        // SAFETY: the host's picture, valid through the call when not null.
        unsafe { hand_picture(&mut frame, out, &mut state.view_pixels) };
    }
    match viewed {
        Ok(Viewed::Drawn) => api::VIEW_DRAWN,
        Ok(Viewed::DrawnMore) => api::VIEW_DRAWN_MORE,
        Ok(Viewed::NotReady) => api::VIEW_NOT_READY,
        Ok(Viewed::Pass) => api::VIEW_PASS,
        Err(_) => {
            state.error = panic_text();
            -1
        }
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
