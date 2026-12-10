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
    assert!(graphics_of((2, 2), GRAPHICS_KITTY, std::ptr::null_mut(), (0, 0)).is_none());
}

#[test]
fn graphics_need_both_sides_of_a_cell_and_tell_the_protocol_found() {
    let mut picture = NcPicture::EMPTY;
    let out = &raw mut picture;
    assert_eq!(
        graphics_of((0, 3), GRAPHICS_KITTY, out, (0, 0)),
        None,
        "no width"
    );
    assert_eq!(
        graphics_of((3, 0), GRAPHICS_KITTY, out, (0, 0)),
        None,
        "no height"
    );
    assert_eq!(
        graphics_of((2, 3), api::GRAPHICS_SIXEL, out, (0, 0)),
        Some(Graphics {
            cell: (2, 3),
            found: Some(Protocol::Sixel),
            screen: None,
        })
    );
    assert_eq!(
        graphics_of((2, 3), api::GRAPHICS_NONE, out, (0, 0)),
        Some(Graphics {
            cell: (2, 3),
            found: None,
            screen: None,
        }),
        "pixels the plugin may draw by a protocol it names"
    );
}

/// U10d: the monitor's pixels told with a terminal's cell or without one (the cells only then); a
/// monitor of no side is none.
#[test]
fn graphics_tell_the_monitor_a_screen_picture_covers() {
    let mut picture = NcPicture::EMPTY;
    let out = &raw mut picture;
    assert_eq!(
        graphics_of((0, 0), api::GRAPHICS_SIXEL, out, (1920, 1080)),
        Some(Graphics {
            cell: (0, 0),
            found: None,
            screen: Some((1920, 1080)),
        })
    );
    assert_eq!(
        graphics_of((8, 16), api::GRAPHICS_WINDOW, out, (2560, 1440)),
        Some(Graphics {
            cell: (8, 16),
            found: Some(Protocol::Window),
            screen: Some((2560, 1440)),
        })
    );
    assert_eq!(
        graphics_of((0, 0), api::GRAPHICS_NONE, out, (1920, 0)),
        None
    );
    assert_eq!(
        graphics_of((8, 16), api::GRAPHICS_NONE, out, (0, 1080)).and_then(|g| g.screen),
        None
    );
    assert_eq!(Protocol::code(Some(Protocol::Screen)), api::GRAPHICS_SCREEN);
}

#[test]
fn every_field_of_the_picture_is_handed_over_as_it_was_put() {
    let mut cells = [NcCell::BLANK; 40];
    let mut frame = Frame::new(10, 4, &mut cells);
    frame.picture = Some(Picture {
        at: (3, 1),
        cells: (4, 2),
        size: (8, 6),
        pixels: vec![1; 192],
        key: 77,
        protocol: Some(Protocol::Sixel),
    });
    let mut out = NcPicture::EMPTY;
    let mut kept = Vec::new();
    // SAFETY: `out` lives through the call.
    unsafe { hand_picture(&mut frame, &raw mut out, &mut kept) };
    assert_eq!((out.x, out.y), (3, 1));
    assert_eq!((out.cols, out.rows), (4, 2));
    assert_eq!((out.width, out.height), (8, 6));
    assert_eq!((out.key, out.protocol), (77, api::GRAPHICS_SIXEL));
    assert_eq!(out.len, 192);
    assert_eq!(out.pixels, kept.as_ptr(), "the plugin's own copy");
    assert_eq!(kept, vec![1; 192]);
    assert!(frame.picture.is_none(), "taken");

    let mut frame = Frame::new(10, 4, &mut cells);
    frame.picture = Some(Picture {
        at: (0, 0),
        cells: (1, 1),
        size: (1, 1),
        pixels: vec![2; 4],
        key: 1,
        protocol: None,
    });
    let mut kept = vec![5];
    // SAFETY: a null place is never written.
    unsafe { hand_picture(&mut frame, std::ptr::null_mut(), &mut kept) };
    assert_eq!(kept, [5], "nowhere to hand it: the kept pixels untouched");
}

/// A plugin that puts a picture and answers as the file's name says: `wait`, `pass`, `boom` (panics).
struct Moody;

impl Plugin for Moody {
    fn new(_host: Host) -> Self {
        Self
    }

    fn info(&self) -> Info {
        Info {
            title: "Moody".to_string(),
            description: String::new(),
            author: String::new(),
            version: "1".to_string(),
        }
    }

    fn quick_view(&mut self, path: &Path, frame: &mut Frame<'_>) -> Viewed {
        frame.put(0, 0, 'm', Style::default());
        frame.picture(Picture {
            at: (0, 0),
            cells: (1, 1),
            size: (1, 1),
            pixels: vec![3; 4],
            key: 9,
            protocol: None,
        });
        match path.to_str() {
            Some("wait") => Viewed::NotReady,
            Some("pass") => Viewed::Pass,
            Some("boom") => panic!("boom"),
            _ => Viewed::Drawn,
        }
    }
}

/// `Moody`'s quick view of `path` in `width` x 1 cells with a cell of 1 x 1 pixels: its code, the
/// first cell's character and whether a picture was handed over.
fn moody(path: &str, width: u32) -> (i32, u32, bool) {
    let host = host(API_VERSION);
    let mut cells = [NcCell::BLANK; 2];
    let mut picture = NcPicture::EMPTY;
    let mut pixels = NcViewPixels {
        cell_width: 1,
        cell_height: 1,
        graphics: GRAPHICS_KITTY,
        picture: &raw mut picture,
    };
    // SAFETY: as in `viewed`.
    unsafe {
        let table = &*entry::<Moody>(&raw const host);
        let code = (table.view)(
            table.state,
            NcStr::new(path),
            width,
            1,
            cells.as_mut_ptr(),
            &raw mut pixels,
        );
        (table.release)(table.state);
        (code, cells[0].ch, !picture.pixels.is_null())
    }
}

#[test]
fn each_answer_has_its_code_and_only_a_drawn_one_hands_its_picture() {
    let m = u32::from('m');
    assert_eq!(moody("a.png", 2), (api::VIEW_DRAWN, m, true));
    assert_eq!(moody("wait", 2), (api::VIEW_NOT_READY, m, false));
    assert_eq!(moody("pass", 2), (api::VIEW_PASS, m, false));
    assert_eq!(moody("boom", 2), (-1, m, false), "a panic is an error");
    assert_eq!(
        moody("a.png", 0),
        (api::VIEW_PASS, NcCell::BLANK.ch, false),
        "no cells: not asked"
    );
}
