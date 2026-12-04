//! The quick view's call (API 17, ADR-0038 §5, PictureView's quick view): a disk's file of a plugin's
//! view masks drawn by the plugin in the quick view's area, quietly (no window), at once; with a picture
//! in real pixels over its cells where the terminal draws them (API 20, U8b).

use std::path::Path;

use nc_plugin_api::{
    NcCell, NcPicture, NcStr, NcViewPixels, VIEW_DRAWN, VIEW_DRAWN_MORE, VIEW_NOT_READY,
};

use super::Loaded;
use super::open_calls::exact;
use super::window_calls::{cell_of, picture_of};
use crate::plugin_host::plugin_window::{Frame, Graphics, Picture};

/// What the plugin did with the quick view's area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickViewed {
    /// Its cells, the picture over them, and whether it is asked again at the next tick (it shows
    /// what it has while it reads the file).
    Drawn {
        frame: Frame,
        picture: Option<Picture>,
        more: bool,
    },
    /// Not ready yet: asked again at the next tick.
    NotReady,
    /// Not its file (or it failed): the program's quick view.
    Pass,
}

impl Loaded {
    /// The file `path` drawn in `width` x `height` cells, in real pixels by `graphics` if it puts a
    /// picture.
    pub fn quick_view(
        &self,
        path: &Path,
        (width, height): (u16, u16),
        graphics: Graphics,
    ) -> QuickViewed {
        let Ok(path) = exact(path) else {
            return QuickViewed::Pass;
        };
        if width == 0 || height == 0 {
            return QuickViewed::Pass;
        }
        self.quietly(|| self.quick_view_now(&path, (width, height), graphics))
    }

    fn quick_view_now(&self, path: &str, size: (u16, u16), graphics: Graphics) -> QuickViewed {
        let (width, height) = size;
        let table = self.table();
        let mut cells = vec![NcCell::BLANK; usize::from(width) * usize::from(height)];
        let mut picture = NcPicture::EMPTY;
        let mut pixels = NcViewPixels {
            cell_width: u32::from(graphics.cell.0),
            cell_height: u32::from(graphics.cell.1),
            graphics: graphics.found,
            picture: &raw mut picture,
        };
        let drawn_in_pixels = graphics.cell.0 > 0 && graphics.cell.1 > 0;
        let given: *mut NcViewPixels = if drawn_in_pixels {
            &raw mut pixels
        } else {
            std::ptr::null_mut()
        };
        // SAFETY: the plugin's own table and state; the text, the cells, the pixels' place and its
        // picture live through the call, the plugin writes at most `width * height` cells.
        let code = unsafe {
            (table.view)(
                table.state,
                NcStr::new(path),
                u32::from(width),
                u32::from(height),
                cells.as_mut_ptr(),
                given,
            )
        };
        let more = match code {
            VIEW_DRAWN => false,
            VIEW_DRAWN_MORE => true,
            VIEW_NOT_READY => return QuickViewed::NotReady,
            _ => return QuickViewed::Pass,
        };
        // SAFETY: the plugin's pixels, valid until its next call; read on its thread before it.
        let picture = drawn_in_pixels
            .then(|| unsafe { picture_of(&picture, size, graphics.cell) })
            .flatten();
        QuickViewed::Drawn {
            frame: Frame {
                width,
                height,
                cells: cells.iter().map(cell_of).collect(),
            },
            picture,
            more,
        }
    }
}
