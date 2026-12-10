use super::*;
use crate::view::Auto;

const RED: [u8; 4] = [255, 0, 0, 255];

fn frame(width: u32, height: u32) -> Frame {
    Frame {
        width,
        height,
        rgba: [RED]
            .repeat(usize::try_from(width * height).unwrap())
            .concat(),
        delay: 0,
    }
}

fn at_100(area: (u32, u32)) -> View {
    View {
        auto: Auto::Off,
        zoom: 1.0,
        area,
        ..View::default()
    }
}

fn graphics(found: Option<Protocol>) -> Option<Graphics> {
    Some(Graphics {
        cell: (10, 20),
        found,
        screen: None,
    })
}

#[test]
fn the_mode_follows_the_setting_and_what_was_found() {
    let sixel = Mode::Pixels {
        cell: (10, 20),
        protocol: None,
        shown: Protocol::Sixel,
    };
    assert_eq!(
        Mode::of(Display::Auto, graphics(Some(Protocol::Sixel)), None),
        sixel
    );
    assert_eq!(Mode::of(Display::Auto, graphics(None), None), Mode::Cells);
    assert_eq!(Mode::of(Display::Auto, None, None), Mode::Cells);
    assert_eq!(
        Mode::of(Display::Cells, graphics(Some(Protocol::Sixel)), None),
        Mode::Cells
    );
    let kitty = Mode::of(Display::Kitty, graphics(None), None);
    assert_eq!(
        kitty,
        Mode::Pixels {
            cell: (10, 20),
            protocol: Some(Protocol::Kitty),
            shown: Protocol::Kitty,
        }
    );
    assert_eq!(
        Mode::of(Display::Kitty, None, None),
        Mode::Cells,
        "no pixels: cells"
    );
}

#[test]
fn the_mode_tells_its_scale_and_name() {
    assert_eq!(Mode::Cells.scale(), (1, 2));
    assert_eq!(Mode::Cells.name(), "cells");
    let sixel = Mode::of(Display::Sixel, graphics(None), None);
    assert_eq!(sixel.scale(), (10, 20));
    assert_eq!(sixel.name(), "sixel");
    assert_eq!(
        Mode::of(Display::Kitty, graphics(None), None).name(),
        "kitty"
    );
}

/// U7c: the classic console's window, found or named, is pixels of the console's cell.
#[test]
fn the_console_window_draws_pixels() {
    let found = Mode::of(Display::Auto, graphics(Some(Protocol::Window)), None);
    assert_eq!(
        found,
        Mode::Pixels {
            cell: (10, 20),
            protocol: None,
            shown: Protocol::Window,
        }
    );
    assert_eq!(found.name(), "window");
    assert_eq!(found.scale(), (10, 20));
    assert_eq!(
        Mode::of(Display::Window, graphics(None), None),
        Mode::Pixels {
            cell: (10, 20),
            protocol: Some(Protocol::Window),
            shown: Protocol::Window,
        }
    );
    assert_eq!(
        Mode::of(Display::Cells, graphics(Some(Protocol::Window)), None),
        Mode::Cells
    );
}

#[test]
fn spans_cover_the_cells_under_the_pixels() {
    assert_eq!(span(15.0, 10.0, 10, 8), Some((1, 3)));
    assert_eq!(span(-5.0, 100.0, 10, 8), Some((0, 8)));
    assert_eq!(span(-20.0, 10.0, 10, 8), None);
    assert_eq!(span(90.0, 10.0, 10, 8), None);
    assert_eq!(span(0.0, 20.0, 10, 8), Some((0, 2)));
}

#[test]
fn a_small_picture_covers_its_cells_only_transparent_around() {
    // 15 x 10 pixels at 100% in an area of 4 x 2 cells of 10 x 20: centred at (12.5, 15).
    let view = at_100((40, 40));
    let picture = picture(&frame(15, 10), &view, (10, 20), (4, 2), 1).unwrap();
    assert_eq!(picture.at, (1, 1));
    assert_eq!(picture.cells, (2, 2));
    assert_eq!(picture.size, (20, 40));
    assert_eq!(picture.pixels.len(), 20 * 40 * 4);
    let pixel = |x: usize, y: usize| {
        let at = (y * 20 + x) * 4;
        picture.pixels[at..at + 4].to_vec()
    };
    assert_eq!(pixel(0, 0), [0, 0, 0, 0], "outside the picture");
    assert_eq!(pixel(5, 18), RED, "inside");
    assert_eq!(pixel(19, 39), [0, 0, 0, 0]);
}

#[test]
fn half_transparent_pixels_go_with_their_opacity() {
    let half = Frame {
        width: 10,
        height: 20,
        rgba: [0, 128, 255, 128].repeat(200),
        delay: 0,
    };
    let picture = picture(&half, &at_100((10, 20)), (10, 20), (1, 1), 0).unwrap();
    assert_eq!(
        picture.pixels[..4],
        [0, 128, 255, 128],
        "the program lays it over what is under it"
    );
}

#[test]
fn a_picture_scrolled_away_covers_nothing() {
    let mut view = at_100((40, 40));
    view.free = true;
    view.center = (100.0, 0.0);
    assert!(picture(&frame(15, 10), &view, (10, 20), (4, 2), 0).is_none());
}

#[test]
fn rows_made_by_the_cores_are_every_pixel_in_its_place() {
    // U11b: 3 x 101 rows in bands among the threads, each pixel its own x and y.
    let pixels = made_by_rows((3, 101), &|x, y| {
        [u8::try_from(x).unwrap(), u8::try_from(y).unwrap(), 7, 255]
    });
    let wanted: Vec<u8> = (0..101u8)
        .flat_map(|y| (0..3u8).flat_map(move |x| [x, y, 7, 255]))
        .collect();
    assert_eq!(pixels, wanted);
    assert!(made_by_rows((0, 5), &|_, _| [1; 4]).is_empty());
    assert!(made_by_rows((5, 0), &|_, _| [1; 4]).is_empty());
}

#[test]
fn keys_follow_their_parts() {
    assert_eq!(key_of(&("a", 1)), key_of(&("a", 1)));
    assert_ne!(key_of(&("a", 1)), key_of(&("a", 2)));
}
