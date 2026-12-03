//! The quick view's call (API 17, ADR-0038 §5, PictureView's quick view): a disk's file of a plugin's
//! view masks drawn by the plugin in the quick view's area, quietly (no window), at once.

use std::path::Path;

use nc_plugin_api::{NcCell, NcStr, VIEW_DRAWN, VIEW_NOT_READY};

use super::Loaded;
use super::open_calls::exact;
use super::window_calls::cell_of;
use crate::plugin_host::plugin_window::Frame;

/// What the plugin did with the quick view's area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickViewed {
    /// Its cells.
    Drawn(Frame),
    /// Not ready yet: asked again at the next tick.
    NotReady,
    /// Not its file (or it failed): the program's quick view.
    Pass,
}

impl Loaded {
    /// The file `path` drawn in `width` x `height` cells.
    pub fn quick_view(&self, path: &Path, (width, height): (u16, u16)) -> QuickViewed {
        let Ok(path) = exact(path) else {
            return QuickViewed::Pass;
        };
        if width == 0 || height == 0 {
            return QuickViewed::Pass;
        }
        self.quietly(|| self.quick_view_now(&path, width, height))
    }

    fn quick_view_now(&self, path: &str, width: u16, height: u16) -> QuickViewed {
        let table = self.table();
        let mut cells = vec![NcCell::BLANK; usize::from(width) * usize::from(height)];
        // SAFETY: the plugin's own table and state; the text and the cells live through the call, the
        // plugin writes at most `width * height` of them.
        let code = unsafe {
            (table.view)(
                table.state,
                NcStr::new(path),
                u32::from(width),
                u32::from(height),
                cells.as_mut_ptr(),
            )
        };
        match code {
            VIEW_DRAWN => QuickViewed::Drawn(Frame {
                width,
                height,
                cells: cells.iter().map(cell_of).collect(),
            }),
            VIEW_NOT_READY => QuickViewed::NotReady,
            _ => QuickViewed::Pass,
        }
    }
}
