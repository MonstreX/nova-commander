use super::*;

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn the_palette_takes_the_cubes_corners_without_dither() {
    // The thresholds around the middle leave the ends where they are.
    assert_eq!(index_of([0, 0, 0], 0, 0), 0);
    assert_eq!(index_of([255, 255, 255], 0, 0), COLORS - 1);
    assert_eq!(index_of([255, 0, 0], 1, 1), 5 * 7 * 6);
    assert_eq!(index_of([0, 0, 255], 3, 2), 5);
    assert_eq!(percent_of(COLORS - 1), [100, 100, 100]);
    assert_eq!(percent_of(5 * 7 * 6), [100, 0, 0]);
    assert_eq!(percent_of(6), [0, 16, 0]);
}

#[test]
fn a_middle_grey_is_dithered_between_two_levels() {
    let indexes: Vec<usize> = (0..4)
        .flat_map(|y| (0..4).map(move |x| index_of([128, 128, 128], x, y)))
        .collect();
    let lowest = *indexes.iter().min().unwrap();
    let highest = *indexes.iter().max().unwrap();
    assert!(lowest < highest, "two levels in the 4 x 4");
}

#[test]
fn transparency_shows_the_backdrop() {
    assert_eq!(over([200, 100, 0, 255], [9, 9, 9]), [200, 100, 0]);
    assert_eq!(over([200, 100, 0, 0], [9, 9, 9]), [9, 9, 9]);
    assert_eq!(over([255, 255, 255, 128], [0, 0, 0]), [128, 128, 128]);
}

#[test]
fn runs_repeat_and_blank_ends_are_left_out() {
    let mut out = String::new();
    put_run(&mut out, &[1, 1, 1, 1, 1, 2, 2, 0, 0]);
    assert_eq!(out, "!5@AA");
    let mut out = String::new();
    put_run(&mut out, &[0, 63, 0]);
    assert_eq!(out, "?~");
}

#[test]
fn a_picture_is_its_head_palette_bands_and_end() {
    // 2 x 7: the top six rows white, the last black - two bands.
    let mut rgba = vec![255; 2 * 6 * 4];
    rgba.extend([0, 0, 0, 255, 0, 0, 0, 255]);
    let sixel = text(&encode((2, 7), &rgba, [0, 0, 0]));
    assert_eq!(
        sixel,
        "\x1bP0;1;0q\"1;1;2;7#0;2;0;0;0#251;2;100;100;100#251~~-#0@@-\x1b\\"
    );
}

#[test]
fn a_tall_picture_made_by_the_cores_is_the_one_made_in_one_go() {
    // U11b: the bands shared among threads join to the same bands, the palette of every share's colours.
    let (width, height) = (5, 6 * 40 + 1);
    let rgba: Vec<u8> = (0..width * height)
        .flat_map(|at| {
            let shade = u8::try_from(at % 256).unwrap();
            [shade, 255 - shade, shade / 2, 255]
        })
        .collect();
    let indexes = indexes_of((width, 0..height), &rgba, [0, 0, 0]);
    let mut palette = String::new();
    for index in 0..COLORS {
        if indexes.contains(&u8::try_from(index).unwrap()) {
            let [red, green, blue] = percent_of(index);
            palette.push_str(&format!("#{index};2;{red};{green};{blue}"));
        }
    }
    let whole = format!(
        "\x1bP0;1;0q\"1;1;{width};{height}{palette}{}\x1b\\",
        bands_of(width, &indexes)
    );
    assert_eq!(text(&encode((width, height), &rgba, [0, 0, 0])), whole);
    assert_eq!(
        text(&encode((0, 3), &[], [0, 0, 0])),
        "\x1bP0;1;0q\"1;1;0;3\x1b\\"
    );
}

#[test]
fn a_transparent_picture_takes_the_backdrops_colour() {
    let sixel = text(&encode((1, 1), &[50, 60, 70, 0], [255, 0, 0]));
    assert!(sixel.contains("#210;2;100;0;0"), "{sixel}");
}
