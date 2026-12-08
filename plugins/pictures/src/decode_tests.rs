use std::fs::File;

use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Rgba, RgbaImage};

use super::*;

fn png(dir: &Path, name: &str, width: u32, height: u32) -> std::path::PathBuf {
    let path = dir.join(name);
    let image = RgbaImage::from_fn(width, height, |x, y| Rgba([x as u8, y as u8, 7, 255]));
    image.save_with_format(&path, ImageFormat::Png).unwrap();
    path
}

#[test]
fn a_png_is_one_frame_with_its_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let path = png(dir.path(), "a.png", 3, 2);
    let picture = decode(&path, 0).unwrap();
    assert_eq!(picture.format, "PNG");
    assert_eq!((picture.width(), picture.height()), (3, 2));
    assert_eq!(picture.frames.len(), 1);
    assert!(!picture.animated());
    assert_eq!(picture.pages, 1);
    assert_eq!(picture.bits, 32);
    assert_eq!(picture.frames[0].pixel(2, 1), [2, 1, 7, 255]);
    assert_eq!(picture.frames[0].pixel(9, 9), [0; 4]);
    assert_eq!(dimensions(&path), Some((3, 2)));
}

/// PNG's CRC-32 of a chunk's type and data.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// `path`'s PNG given an eXIf chunk naming `orientation` (1-8) before its pixels, as a camera's.
fn with_orientation(path: &Path, orientation: u8) {
    let png = std::fs::read(path).unwrap();
    // A big-endian TIFF head, one IFD of one entry: 0x0112 Orientation, SHORT, 1, the value.
    let mut exif = *b"MM\x00\x2a\x00\x00\x00\x08\x00\x01\x01\x12\x00\x03\x00\x00\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00";
    exif[19] = orientation;
    let mut chunk = (exif.len() as u32).to_be_bytes().to_vec();
    let mut body = b"eXIf".to_vec();
    body.extend_from_slice(&exif);
    chunk.extend_from_slice(&body);
    chunk.extend_from_slice(&crc32(&body).to_be_bytes());
    // After the signature (8) and IHDR (25).
    let mut out = png[..33].to_vec();
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&png[33..]);
    std::fs::write(path, out).unwrap();
}

#[test]
fn a_picture_stands_as_its_exif_says() {
    let dir = tempfile::tempdir().unwrap();
    let path = png(dir.path(), "phone.png", 3, 2);
    with_orientation(&path, 6);
    let picture = decode(&path, 0).unwrap();
    assert_eq!(
        (picture.width(), picture.height()),
        (2, 3),
        "6: turned a quarter clockwise"
    );
    // Clockwise: the old bottom left (0, 1) is the new top left.
    assert_eq!(picture.frames[0].pixel(0, 0), [0, 1, 7, 255]);
    assert_eq!(picture.frames[0].pixel(1, 2), [2, 0, 7, 255]);
    assert_eq!(
        dimensions(&path),
        Some((2, 3)),
        "the head's size turned too"
    );

    let mirrored = png(dir.path(), "mirror.png", 3, 2);
    with_orientation(&mirrored, 2);
    let picture = decode(&mirrored, 0).unwrap();
    assert_eq!((picture.width(), picture.height()), (3, 2));
    assert_eq!(picture.frames[0].pixel(0, 0), [2, 0, 7, 255], "2: mirrored");
    assert_eq!(dimensions(&mirrored), Some((3, 2)));
}

#[test]
fn every_turned_orientation_swaps_the_heads_size_and_the_others_keep_it() {
    let dir = tempfile::tempdir().unwrap();
    for orientation in 1..=8u8 {
        let path = png(dir.path(), &format!("o{orientation}.png"), 3, 2);
        with_orientation(&path, orientation);
        let turned = orientation >= 5;
        let size = if turned { (2, 3) } else { (3, 2) };
        assert_eq!(dimensions(&path), Some(size), "orientation {orientation}");
        let picture = decode(&path, 0).unwrap();
        assert_eq!(
            (picture.width(), picture.height()),
            size,
            "orientation {orientation} decoded as the head tells"
        );
    }
}

#[test]
fn each_orientation_moves_the_pixels_its_way() {
    let dir = tempfile::tempdir().unwrap();
    // The new top left pixel: the old one it comes from in a 3 x 2 picture (x, y, 7).
    let cases = [(1, [0, 0]), (3, [2, 1]), (4, [0, 1]), (8, [2, 0])];
    for (orientation, [x, y]) in cases {
        let path = png(dir.path(), &format!("p{orientation}.png"), 3, 2);
        with_orientation(&path, orientation);
        let picture = decode(&path, 0).unwrap();
        assert_eq!(
            picture.frames[0].pixel(0, 0),
            [x, y, 7, 255],
            "orientation {orientation}"
        );
    }
    let path = png(dir.path(), "ccw.png", 3, 2);
    with_orientation(&path, 8);
    let picture = decode(&path, 0).unwrap();
    assert_eq!(
        picture.frames[0].pixel(1, 2),
        [0, 1, 7, 255],
        "8: turned a quarter counter-clockwise"
    );
}

#[test]
fn the_bytes_tell_the_format_not_the_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = png(dir.path(), "picture.jpg", 2, 2);
    assert_eq!(format_of(&path), Some(ImageFormat::Png));
    assert_eq!(decode(&path, 0).unwrap().format, "PNG");
}

#[test]
fn a_text_file_is_no_picture() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "hello, this is text").unwrap();
    assert_eq!(format_of(&path), None);
    assert!(decode(&path, 0).is_err());
    assert_eq!(dimensions(&path), None);
}

#[test]
fn a_gif_animation_keeps_its_frames_and_delays() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.gif");
    let mut encoder = GifEncoder::new(File::create(&path).unwrap());
    encoder.set_repeat(Repeat::Infinite).unwrap();
    for (shade, ms) in [(10u8, 100u32), (200, 250)] {
        let image = RgbaImage::from_pixel(4, 4, Rgba([shade, shade, shade, 255]));
        let frame = image::Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(ms, 1));
        encoder.encode_frame(frame).unwrap();
    }
    drop(encoder);
    let picture = decode(&path, 0).unwrap();
    assert_eq!(picture.format, "GIF");
    assert!(picture.animated());
    assert_eq!(picture.frames.len(), 2);
    assert_eq!(picture.frames[0].delay, 100);
    assert_eq!(picture.frames[1].delay, 250);
    assert_eq!(picture.frames[1].pixel(0, 0)[0], 200);
}

#[test]
fn a_tiff_with_two_pages_shows_each() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.tif");
    let mut encoder = tiff::encoder::TiffEncoder::new(File::create(&path).unwrap()).unwrap();
    encoder
        .write_image::<tiff::encoder::colortype::RGB8>(2, 1, &[1, 2, 3, 4, 5, 6])
        .unwrap();
    encoder
        .write_image::<tiff::encoder::colortype::Gray8>(1, 3, &[9, 8, 7])
        .unwrap();
    drop(encoder);
    assert_eq!(pages::count(&path), 2);
    let first = decode(&path, 0).unwrap();
    assert_eq!((first.page, first.pages), (0, 2));
    assert_eq!(first.frames[0].pixel(1, 0), [4, 5, 6, 255]);
    let second = decode(&path, 1).unwrap();
    assert_eq!((second.page, second.pages), (1, 2));
    assert_eq!((second.width(), second.height()), (1, 3));
    assert_eq!(second.bits, 8);
    assert_eq!(second.frames[0].pixel(0, 2), [7, 7, 7, 255]);
    assert_eq!(decode(&path, 5).unwrap().page, 1);
}

#[test]
fn cmyk_and_grey_alpha_become_rgba() {
    assert_eq!(
        pages::to_rgba(tiff::ColorType::CMYK(8), &[0, 255, 0, 0]),
        Some(vec![255, 0, 255, 255])
    );
    assert_eq!(
        pages::to_rgba(tiff::ColorType::GrayA(8), &[5, 6]),
        Some(vec![5, 5, 5, 6])
    );
    assert_eq!(pages::to_rgba(tiff::ColorType::Palette(8), &[1]), None);
}

/// Review C1: a head telling a huge picture is refused before anything is allocated.
#[test]
fn a_picture_too_large_is_not_decoded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge.bmp");
    // A BMP's head of 30000 x 30000 at 24 bits (3.6 GB as RGBA), with no pixels after it.
    let mut bytes = b"BM".to_vec();
    for value in [54u32, 0, 54, 40, 30_000, 30_000] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&24u16.to_le_bytes());
    for value in [0u32, 0, 2835, 2835, 0, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(dimensions(&path), Some((30_000, 30_000)));
    let error = decode(&path, 0).unwrap_err();
    assert_eq!(error, "too large (30000\u{d7}30000)");
    assert!(fits((16_384, 16_384)).is_ok());
    assert!(fits((16_385, 16_384)).is_err());
}

/// Review C1: the limit is exactly 1 GiB of RGBA, whichever side is long, and a size whose product
/// overflows 32 bits is still refused.
#[test]
fn the_limit_is_one_gibibyte_of_rgba() {
    assert_eq!(MOST_BYTES, 1 << 30);
    assert_eq!(fits((1 << 28, 1)), Ok(()), "exactly 1 GiB fits");
    assert_eq!(fits((1, 1 << 28)), Ok(()), "a tall one too");
    assert_eq!(
        fits(((1 << 28) + 1, 1)),
        Err(format!("too large ({}\u{d7}1)", (1u32 << 28) + 1))
    );
    assert_eq!(
        fits((1, (1 << 28) + 1)),
        Err(format!("too large (1\u{d7}{})", (1u32 << 28) + 1))
    );
    assert_eq!(fits((1, 1)), Ok(()));
    assert_eq!(fits((0, u32::MAX)), Ok(()), "nothing to allocate");
    assert_eq!(
        fits((65_536, 65_536)),
        Err("too large (65536\u{d7}65536)".to_string()),
        "2^32 pixels: no wrap to zero"
    );
}

/// Hardening: a size past u64 in bytes is refused, not wrapped (2^31 x 2^31 x 4 is 2^64: nothing) nor a
/// panic.
#[test]
fn a_size_past_u64_is_refused() {
    assert!(fits((u32::MAX, u32::MAX)).is_err());
    assert!(fits((1 << 31, 1 << 31)).is_err());
}
