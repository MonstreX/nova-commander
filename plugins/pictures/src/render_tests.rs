use nc_plugin_sdk::api::NcCell;

use super::*;
use crate::view::Auto;

fn frame(width: u32, height: u32, pixels: &[[u8; 4]]) -> Frame {
    Frame {
        width,
        height,
        rgba: pixels.iter().flatten().copied().collect(),
        delay: 0,
    }
}

fn at_100(area: (u32, u32)) -> View {
    View {
        auto: Auto::Off,
        zoom: 1.0,
        center: (0.0, 0.0),
        area,
        ..View::default()
    }
}

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const CLEAR: [u8; 4] = [9, 9, 9, 0];

#[test]
fn at_100_a_pixel_is_a_half_cell() {
    let picture = frame(2, 2, &[RED, BLUE, BLUE, CLEAR]);
    let view = at_100((2, 2));
    assert_eq!(sample(&picture, &view, 0, 0), Some([255, 0, 0]));
    assert_eq!(sample(&picture, &view, 1, 0), Some([0, 0, 255]));
    assert_eq!(sample(&picture, &view, 0, 1), Some([0, 0, 255]));
    assert_eq!(sample(&picture, &view, 1, 1), None);
}

#[test]
fn outside_the_picture_is_the_background() {
    let picture = frame(1, 1, &[RED]);
    let view = at_100((3, 3));
    assert_eq!(sample(&picture, &view, 1, 1), Some([255, 0, 0]));
    assert_eq!(sample(&picture, &view, 0, 1), None);
    assert_eq!(sample(&picture, &view, 2, 2), None);
}

#[test]
fn drawn_smaller_the_pixels_are_averaged() {
    let picture = frame(2, 1, &[RED, BLUE]);
    let view = View {
        auto: Auto::Fit,
        ..at_100((1, 1))
    };
    assert_eq!(sample(&picture, &view, 0, 0), Some([127, 0, 127]));
}

#[test]
fn half_transparent_pixels_keep_the_opaque_ones_colour() {
    let picture = frame(2, 1, &[RED, [0, 255, 0, 85]]);
    let view = View {
        auto: Auto::Fit,
        ..at_100((1, 1))
    };
    assert_eq!(sample(&picture, &view, 0, 0), Some([191, 63, 0]));
    let faint = frame(2, 1, &[CLEAR, [0, 255, 0, 85]]);
    assert_eq!(sample(&faint, &view, 0, 0), None);
}

#[test]
fn the_real_pixels_keep_their_opacity() {
    let view = at_100((2, 1));
    let half_blue = frame(2, 1, &[[0, 128, 255, 128], [0, 128, 255, 127]]);
    let placing = Placing::of(&half_blue, &view);
    assert_eq!(
        sample_rgba_at(&half_blue, placing, 0, 0),
        Some([0, 128, 255, 128]),
        "laid over what is under it, not drawn opaque"
    );
    assert_eq!(
        sample_rgba_at(&half_blue, placing, 1, 0),
        Some([0, 128, 255, 127])
    );
    assert_eq!(
        sample(&half_blue, &view, 1, 0),
        None,
        "in cells: under half, none"
    );
    let clear = frame(1, 1, &[CLEAR]);
    let placing = Placing::of(&clear, &at_100((1, 1)));
    assert_eq!(sample_rgba_at(&clear, placing, 0, 0), None, "wholly clear");
    assert_eq!(sample_rgba_at(&clear, placing, 5, 0), None, "outside");

    let mixed = frame(2, 1, &[RED, [0, 255, 0, 85]]);
    let fit = View {
        auto: Auto::Fit,
        ..at_100((1, 1))
    };
    let placing = Placing::of(&mixed, &fit);
    assert_eq!(
        sample_rgba_at(&mixed, placing, 0, 0),
        Some([191, 63, 0, 170]),
        "averaged: the colours by their opacity, the opacity plain"
    );
}

#[test]
fn drawn_larger_the_pixels_repeat() {
    let picture = frame(1, 1, &[BLUE]);
    let view = View {
        auto: Auto::Off,
        zoom: 4.0,
        ..at_100((4, 4))
    };
    assert_eq!(sample(&picture, &view, 0, 0), Some([0, 0, 255]));
    assert_eq!(sample(&picture, &view, 3, 3), Some([0, 0, 255]));
}

#[test]
fn cells_take_the_half_blocks() {
    let red = Color::Rgb(255, 0, 0);
    let blue = Color::Rgb(0, 0, 255);
    let back = Color::Role(BACKGROUND);
    assert_eq!(cell(None, None), (' ', Style::new(back, back)));
    assert_eq!(cell(Some([255, 0, 0]), None), ('▀', Style::new(red, back)));
    assert_eq!(cell(None, Some([0, 0, 255])), ('▄', Style::new(blue, back)));
    assert_eq!(
        cell(Some([0, 0, 255]), Some([0, 0, 255])),
        (' ', Style::new(blue, blue))
    );
    assert_eq!(
        cell(Some([255, 0, 0]), Some([0, 0, 255])),
        ('▀', Style::new(red, blue))
    );
}

#[test]
fn draw_fills_the_rows_given() {
    let picture = frame(1, 2, &[RED, BLUE]);
    let view = at_100((1, 2));
    let mut buffer = vec![NcCell::BLANK; 2];
    let mut cells = Cells::new(1, 2, &mut buffer);
    draw(&picture, &view, &mut cells, 1, 1);
    assert_eq!(buffer[0], NcCell::BLANK);
    assert_eq!(buffer[1].ch, u32::from('▀'));
}
