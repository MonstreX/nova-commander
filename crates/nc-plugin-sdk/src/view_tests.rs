use std::path::Path;

use super::*;
use crate::api::{API_VERSION, GRAPHICS_KITTY, NcPicture, NcViewPixels};
use crate::tests::host;
use crate::{Host, Info, Picture, Plugin, Style, entry};

/// A plugin whose quick view writes "x", puts a 1-cell picture where pixels are given, and asks to be
/// asked again for a file named `more`.
struct Viewer;

impl Plugin for Viewer {
    fn new(_host: Host) -> Self {
        Self
    }

    fn info(&self) -> Info {
        Info {
            title: "Viewer".to_string(),
            description: String::new(),
            author: String::new(),
            version: "1".to_string(),
        }
    }

    fn quick_view(&mut self, path: &Path, frame: &mut Frame<'_>) -> Viewed {
        frame.put(0, 0, 'x', Style::default());
        if let Some(graphics) = frame.graphics {
            let (width, height) = graphics.cell;
            frame.picture(Picture {
                at: (0, 0),
                cells: (1, 1),
                size: (width, height),
                pixels: vec![9; (width * height * 4) as usize],
                key: 5,
                protocol: None,
            });
        }
        match path.ends_with("more") {
            true => Viewed::DrawnMore,
            false => Viewed::Drawn,
        }
    }
}

/// The quick view of `path` in 2 x 1 cells with `pixels`: its code, the cells' first character.
fn viewed(path: &str, pixels: *mut NcViewPixels) -> (i32, u32) {
    let host = host(API_VERSION);
    let mut cells = [NcCell::BLANK; 2];
    // SAFETY: the host's table lives through the calls; the state is the table's own, the cells and
    // the pixels' place live through the call.
    unsafe {
        let table = &*entry::<Viewer>(&raw const host);
        let code = (table.view)(
            table.state,
            NcStr::new(path),
            2,
            1,
            cells.as_mut_ptr(),
            pixels,
        );
        (table.release)(table.state);
        (code, cells[0].ch)
    }
}

#[test]
fn the_picture_is_handed_over_where_pixels_are_given() {
    let mut picture = NcPicture::EMPTY;
    let mut pixels = NcViewPixels {
        cell_width: 2,
        cell_height: 3,
        graphics: GRAPHICS_KITTY,
        picture: &raw mut picture,
    };
    let (code, ch) = viewed("a.png", &raw mut pixels);
    assert_eq!(code, api::VIEW_DRAWN);
    assert_eq!(ch, u32::from('x'));
    assert_eq!((picture.width, picture.height, picture.key), (2, 3, 5));
    assert_eq!(picture.len, 24, "its pixels kept for the host");
    assert!(!picture.pixels.is_null());
}

#[test]
fn no_pixels_or_no_cell_put_no_picture_and_more_is_told() {
    let (code, ch) = viewed("a.png", std::ptr::null_mut());
    assert_eq!(
        (code, ch),
        (api::VIEW_DRAWN, u32::from('x')),
        "null tolerated"
    );

    let mut picture = NcPicture::EMPTY;
    let mut none = NcViewPixels {
        cell_width: 0,
        cell_height: 0,
        graphics: GRAPHICS_KITTY,
        picture: &raw mut picture,
    };
    assert_eq!(viewed("a.png", &raw mut none).0, api::VIEW_DRAWN);
    assert!(
        picture.pixels.is_null(),
        "a cell of 0: no graphics, no picture"
    );

    assert_eq!(viewed("more", std::ptr::null_mut()).0, api::VIEW_DRAWN_MORE);
    assert!(graphics_of((2, 2), GRAPHICS_KITTY, std::ptr::null_mut()).is_none());
}
