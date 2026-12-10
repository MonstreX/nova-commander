//! A plugin's picture read off its draw (API 18): its pixels copied when they are sound and fit the
//! frame, left out otherwise.

use super::*;

/// The pixels of a cell in these tests: the picture below covers its one cell.
const CELL: (u16, u16) = (2, 1);

/// A picture of 2 x 1 pixels over cell (1, 0) of `pixels`.
fn picture(pixels: &[u8]) -> NcPicture {
    NcPicture {
        x: 1,
        y: 0,
        cols: 1,
        rows: 1,
        width: 2,
        height: 1,
        pixels: pixels.as_ptr(),
        len: pixels.len(),
        key: 4,
        protocol: nc_plugin_api::GRAPHICS_KITTY,
    }
}

#[test]
fn a_sound_picture_is_copied() {
    let pixels = [1, 2, 3, 4, 5, 6, 7, 8];
    // SAFETY: the test's pixels, alive through the call.
    let read = unsafe { picture_of(&picture(&pixels), (2, 1), CELL) }.unwrap();
    assert_eq!(read.at, (1, 0));
    assert_eq!(read.cells, (1, 1));
    assert_eq!(read.size, (2, 1));
    assert_eq!(&*read.pixels.0, &pixels);
    assert_eq!(read.key, 4);
    assert_eq!(read.protocol, nc_plugin_api::GRAPHICS_KITTY);
}

/// U10d: a picture over the whole monitor is taken only of the monitor's size and pixels, over all the
/// frame's cells; where the program shows none it is left out.
#[test]
fn a_monitors_picture_is_taken_only_of_its_size() {
    let pixels = [9_u8; 4 * 3 * 4];
    let mut screen = picture(&pixels);
    (screen.width, screen.height) = (4, 3);
    screen.protocol = GRAPHICS_SCREEN;
    // SAFETY: the test's pixels, alive through the calls.
    unsafe {
        let read = screen_picture_of(&screen, (10, 5), Some((4, 3))).unwrap();
        assert_eq!((read.at, read.cells, read.size), ((0, 0), (10, 5), (4, 3)));
        assert_eq!(read.protocol, GRAPHICS_SCREEN);
        assert_eq!(read.key, 4);
        assert!(
            screen_picture_of(&screen, (10, 5), None).is_none(),
            "none shown"
        );
        assert!(screen_picture_of(&screen, (10, 5), Some((4, 4))).is_none());
        let mut short = screen;
        short.len -= 4;
        assert!(screen_picture_of(&short, (10, 5), Some((4, 3))).is_none());
        let mut null = screen;
        null.pixels = std::ptr::null();
        assert!(screen_picture_of(&null, (10, 5), Some((4, 3))).is_none());
        assert!(
            picture_of(&screen, (10, 5), CELL).is_none(),
            "never as a picture over cells"
        );
    }
}

#[test]
fn a_picture_of_the_wrong_length_or_outside_the_frame_is_left_out() {
    let pixels = [0; 8];
    let short = NcPicture {
        len: 7,
        ..picture(&pixels)
    };
    let wide = NcPicture {
        cols: 2,
        ..picture(&pixels)
    };
    let empty = NcPicture {
        rows: 0,
        ..picture(&pixels)
    };
    // SAFETY: the test's pixels, alive through the calls; null is checked first.
    unsafe {
        assert!(picture_of(&short, (2, 1), CELL).is_none());
        assert!(picture_of(&wide, (2, 1), CELL).is_none());
        assert!(picture_of(&empty, (2, 1), CELL).is_none());
        assert!(picture_of(&picture(&pixels), (1, 1), CELL).is_none());
        assert!(picture_of(&NcPicture::EMPTY, (2, 1), CELL).is_none());
    }
}

/// Review I8: pixels not their cells' (they would spill over the screen) are left out; M3: so is a
/// protocol the program does not know.
#[test]
fn a_picture_not_its_cells_size_or_of_an_unknown_protocol_is_left_out() {
    let pixels = [0; 8];
    // API 19's GRAPHICS_WINDOW (3) the last known.
    let unknown = NcPicture {
        protocol: nc_plugin_api::GRAPHICS_WINDOW + 1,
        ..picture(&pixels)
    };
    // SAFETY: the test's pixels, alive through the calls.
    unsafe {
        assert!(picture_of(&picture(&pixels), (2, 1), (1, 1)).is_none());
        assert!(picture_of(&picture(&pixels), (2, 1), (2, 2)).is_none());
        assert!(picture_of(&unknown, (2, 1), CELL).is_none());
        let sixel = NcPicture {
            protocol: nc_plugin_api::GRAPHICS_SIXEL,
            ..picture(&pixels)
        };
        assert!(picture_of(&sixel, (2, 1), CELL).is_some());
        let window = NcPicture {
            protocol: nc_plugin_api::GRAPHICS_WINDOW,
            ..picture(&pixels)
        };
        assert!(picture_of(&window, (2, 1), CELL).is_some());
    }
}

/// M3: no protocol named is the one the program found (kept as none); I8: a picture over several cells
/// has exactly their pixels on both sides, a pixel more or less on either left out.
#[test]
fn a_picture_over_several_cells_has_exactly_their_pixels() {
    let pixels = vec![7u8; 8 * 15 * 4];
    // 2 x 3 cells of 4 x 5 pixels over cell (1, 1) of a frame of 4 x 4.
    let over = |width: u32, height: u32| NcPicture {
        x: 1,
        y: 1,
        cols: 2,
        rows: 3,
        width,
        height,
        pixels: pixels.as_ptr(),
        len: usize::try_from(width * height * 4).unwrap(),
        key: 5,
        protocol: nc_plugin_api::GRAPHICS_NONE,
    };
    let cell = (4, 5);
    // SAFETY: the test's pixels, alive through the calls; `len` never past them.
    unsafe {
        let read = picture_of(&over(8, 15), (4, 4), cell).unwrap();
        assert_eq!(read.size, (8, 15));
        assert_eq!(read.cells, (2, 3));
        assert_eq!(read.protocol, nc_plugin_api::GRAPHICS_NONE);
        assert!(picture_of(&over(8, 14), (4, 4), cell).is_none());
        assert!(picture_of(&over(7, 15), (4, 4), cell).is_none());
        assert!(picture_of(&over(8, 15), (4, 3), cell).is_none(), "taller");
        assert!(
            picture_of(&over(8, 15), (3, 4), cell).is_some(),
            "just fits"
        );
        assert!(picture_of(&over(8, 15), (2, 4), cell).is_none(), "wider");
    }
}
