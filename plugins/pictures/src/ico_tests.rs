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
