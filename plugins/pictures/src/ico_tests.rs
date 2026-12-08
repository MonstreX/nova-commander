use std::io::Cursor;

use image::{GrayImage, ImageFormat, Luma};

use super::*;

/// A grey PNG of `side` pixels (the kind the ICO decoder refuses).
fn grey_png(side: u32) -> Vec<u8> {
    let image = GrayImage::from_fn(side, side, |x, _| Luma([if x == 0 { 200 } else { 30 }]));
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}

/// An icon file of `icons` (each's side in its entry, its data), entries then data in turn.
pub fn icon_file(icons: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let count = u16::try_from(icons.len()).unwrap();
    let mut bytes = vec![0, 0, 1, 0];
    bytes.extend_from_slice(&count.to_le_bytes());
    let mut offset = 6 + 16 * icons.len();
    for (side, data) in icons {
        bytes.extend_from_slice(&[*side, *side, 0, 0, 1, 0, 32, 0]);
        bytes.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        bytes.extend_from_slice(&u32::try_from(offset).unwrap().to_le_bytes());
        offset += data.len();
    }
    for (_, data) in icons {
        bytes.extend_from_slice(data);
    }
    bytes
}

#[test]
fn the_largest_png_icon_is_found() {
    let small = grey_png(16);
    let large = grey_png(48);
    let bitmap = vec![40u8, 0, 0, 0, 1, 2, 3];
    let file = icon_file(&[(16, small.clone()), (48, large.clone()), (0, bitmap)]);
    assert_eq!(
        largest_png(&file),
        Some(large.as_slice()),
        "48 over 16; a 256 (0) one that is no PNG skipped"
    );
    let big = grey_png(4);
    let file = icon_file(&[(48, large), (0, big.clone())]);
    assert_eq!(
        largest_png(&file),
        Some(big.as_slice()),
        "a side of 0 is 256"
    );
}

#[test]
fn an_icons_area_is_its_width_by_its_height() {
    let tall = grey_png(3);
    let square = grey_png(5);
    for (width, height) in [(64u8, 8u8), (8, 64)] {
        let mut file = icon_file(&[(0, tall.clone()), (32, square.clone())]);
        // The first entry's own sides: 512 pixels, under the second's 1024.
        file[6] = width;
        file[7] = height;
        assert_eq!(
            largest_png(&file),
            Some(square.as_slice()),
            "{width} x {height} is less than 32 x 32"
        );
    }
}

#[test]
fn a_cursor_file_is_read_and_other_kinds_are_not() {
    let png = grey_png(4);
    let mut cursor = icon_file(&[(16, png.clone())]);
    cursor[2] = 2;
    assert_eq!(largest_png(&cursor), Some(png.as_slice()), "a cursor's");
    let mut other = icon_file(&[(16, png.clone())]);
    other[2] = 3;
    assert_eq!(largest_png(&other), None, "kind 3");
    let mut high = icon_file(&[(16, png.clone())]);
    high[3] = 1;
    assert_eq!(largest_png(&high), None, "kind 257");
    let mut reserved = icon_file(&[(16, png.clone())]);
    reserved[1] = 1;
    assert_eq!(largest_png(&reserved), None, "its reserved word not 0");
    let mut first = icon_file(&[(16, png)]);
    first[0] = 1;
    assert_eq!(largest_png(&first), None);
}

#[test]
fn an_entry_whose_data_runs_past_the_end_is_skipped() {
    let png = grey_png(4);
    let mut file = icon_file(&[(48, png.clone()), (16, png.clone())]);
    // The first entry's size made one byte more than the file has.
    let size = u32::try_from(file.len()).unwrap();
    file[14..18].copy_from_slice(&size.to_le_bytes());
    assert_eq!(
        largest_png(&file),
        Some(png.as_slice()),
        "the second, whole one"
    );
    let mut far = icon_file(&[(16, png)]);
    far[18..22].copy_from_slice(&u32::MAX.to_le_bytes());
    far[14..18].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(largest_png(&far), None, "no overflow, no panic");
}

#[test]
fn what_is_no_icon_or_has_no_png_gives_none() {
    assert_eq!(largest_png(b"GIF89a....."), None);
    assert_eq!(largest_png(&[0, 0, 1]), None, "too short");
    assert_eq!(largest_png(&icon_file(&[(16, vec![40, 0, 0, 0])])), None);
    let mut cut = icon_file(&[(16, grey_png(16))]);
    cut.truncate(30);
    assert_eq!(largest_png(&cut), None, "an entry past the end");
}

#[test]
fn a_grey_png_icon_the_ico_decoder_refuses_is_decoded_as_a_png() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("grey.ico");
    std::fs::write(&path, icon_file(&[(16, grey_png(16))])).unwrap();
    let refused = image::open(&path).map(|_| ()).unwrap_err().to_string();
    assert!(refused.contains("RGBA"), "the crate's own: {refused}");

    let picture = crate::decode::decode(&path, 0).unwrap();
    assert_eq!(picture.format, "ICO");
    assert_eq!((picture.width(), picture.height()), (16, 16));
    assert_eq!(picture.frames[0].pixel(0, 5), [200, 200, 200, 255]);
    assert_eq!(picture.frames[0].pixel(1, 5), [30, 30, 30, 255]);
    assert_eq!(
        png_icon(&path).map(|png| png.len()),
        Some(grey_png(16).len())
    );
}
