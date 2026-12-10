use std::io::Cursor;

use image::{ImageFormat, Rgb, RgbImage};

use super::*;

/// A JPEG of `width` x `height` in one colour.
fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let picture = RgbImage::from_pixel(width, height, Rgb([200, 30, 30]));
    picture.write_to(&mut out, ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

/// A TIFF head whose first directory has the orientation `turn` (little-endian).
fn tiff_head(turn: u16) -> Vec<u8> {
    let mut head = b"II*\0".to_vec();
    head.extend_from_slice(&8_u32.to_le_bytes());
    head.extend_from_slice(&1_u16.to_le_bytes());
    head.extend_from_slice(&0x112_u16.to_le_bytes());
    head.extend_from_slice(&3_u16.to_le_bytes());
    head.extend_from_slice(&1_u32.to_le_bytes());
    head.extend_from_slice(&turn.to_le_bytes());
    head.extend_from_slice(&[0; 2]);
    head.extend_from_slice(&0_u32.to_le_bytes());
    head
}

/// A lossless JPEG's start, as a RAW's sensor data is coded: never a preview.
fn lossless() -> Vec<u8> {
    let mut data = vec![
        0xFF, 0xD8, 0xFF, 0xC3, 0x00, 0x0B, 8, 0, 64, 0, 64, 1, 1, 0x11, 0,
    ];
    data.extend_from_slice(&[0x12; 40]);
    data
}

/// A RAW of a TIFF head turned `turn`, junk, a sensor's lossless data, a small preview and a large one.
fn raw_file(turn: u16) -> Vec<u8> {
    let mut file = tiff_head(turn);
    file.extend_from_slice(&[0xFF, 0xD8, 0x00, 0x13, 0xFF, 0xD8, 0xFF, 0x00]);
    file.extend_from_slice(&lossless());
    file.extend_from_slice(&jpeg(6, 4));
    file.extend_from_slice(&[0x55; 17]);
    file.extend_from_slice(&jpeg(24, 16));
    file.extend_from_slice(&[0xAA; 9]);
    file
}

/// U10c: the JPEGs in a RAW found to their ends, the sensor's lossless data and junk passed over.
#[test]
fn the_jpegs_in_a_raw_are_found_to_their_ends() {
    let file = raw_file(1);
    let found = jpegs(&file);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!((found[0].size, found[1].size), ((6, 4), (24, 16)));
    let big = jpeg(24, 16);
    assert_eq!(&file[found[1].start..found[1].end], big.as_slice());
    assert_eq!(found[1].end, file.len() - 9);
}

/// The largest preview shown, turned as the RAW's TIFF head says.
#[test]
fn the_largest_preview_is_shown_turned_as_the_raw_says() {
    let (frame, bits) = preview(&raw_file(1)).unwrap();
    assert_eq!((frame.width, frame.height, bits), (24, 16, 24));
    let (turned, _) = preview(&raw_file(6)).unwrap();
    assert_eq!((turned.width, turned.height), (16, 24));
    let pixel = turned.pixel(3, 3);
    assert!(
        pixel[0] > 150 && pixel[1] < 90 && pixel[3] == 255,
        "{pixel:?}"
    );
    assert_eq!(orientation(&raw_file(8)), Some(Orientation::Rotate270));
    assert_eq!(orientation(b"no tiff"), None);
}

/// A file with no preview (or a preview cut short) is told so.
#[test]
fn a_raw_without_a_preview_is_an_error() {
    let mut file = tiff_head(1);
    file.extend_from_slice(&lossless());
    assert!(preview(&file).is_err());
    let whole = jpeg(8, 8);
    let mut cut = tiff_head(1);
    cut.extend_from_slice(&whole[..whole.len() / 2]);
    assert!(jpegs(&cut).is_empty());
    assert!(preview(&cut).is_err());
}

/// A RAW file decoded by its path: the system's codecs reject the made-up one, its preview shows.
#[test]
fn a_raw_file_is_decoded_by_its_path() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("shot.CR2");
    std::fs::write(&path, raw_file(6)).unwrap();
    assert!(looks_raw(&path));
    let (frame, _) = decode(&path).unwrap();
    assert_eq!((frame.width, frame.height), (16, 24));
    let text = temp.path().join("text.nef");
    std::fs::write(&text, "not a raw file at all").unwrap();
    assert!(!looks_raw(&text));
    assert!(decode(&text).is_err());
    assert!(!looks_raw(&temp.path().join("shot.png")));
}

/// A file the system's codecs read (a blue BMP of `codecs`, Windows' own BMP codec standing in for a
/// RAW codec) with a red JPEG preview of `preview` after it.
#[cfg(windows)]
fn codecs_and_preview(codecs: (u32, u32), preview: (u32, u32)) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let picture = RgbImage::from_pixel(codecs.0, codecs.1, Rgb([0, 0, 255]));
    picture.write_to(&mut out, ImageFormat::Bmp).unwrap();
    let mut file = out.into_inner();
    file.extend_from_slice(&jpeg(preview.0, preview.1));
    file
}

/// Review of U10 B4: the codecs' picture is taken when it is not smaller than the largest preview
/// (a TIFF decoder's thumbnail is not the picture); else the preview.
#[cfg(windows)]
#[test]
fn the_codecs_picture_is_taken_only_when_not_smaller_than_the_preview() {
    let temp = tempfile::tempdir().unwrap();
    let decoded = |name: &str, file: Vec<u8>| {
        let path = temp.path().join(name);
        std::fs::write(&path, file).unwrap();
        let (frame, bits) = decode(&path).unwrap();
        let blue = frame.pixel(0, 0)[2] > 150;
        ((frame.width, frame.height), blue, bits)
    };
    assert_eq!(
        decoded("small.nef", codecs_and_preview((4, 3), (24, 16))),
        ((24, 16), false, 24),
        "a thumbnail: the preview"
    );
    assert_eq!(
        decoded("large.nef", codecs_and_preview((40, 30), (24, 16))),
        ((40, 30), true, 24),
        "the codecs' picture"
    );
    assert_eq!(
        decoded("same.nef", codecs_and_preview((16, 24), (24, 16))),
        ((16, 24), true, 24),
        "as large as the preview: the codecs'"
    );
}

/// The steps `decode_in_steps` hands over for the file `name` of `file`, `onward` its answer between
/// them: each picture's size, whether it is blue (the codecs'), whether it is the last.
fn steps_of(name: &str, file: &[u8], onward: bool) -> Vec<((u32, u32), bool, bool)> {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(name);
    std::fs::write(&path, file).unwrap();
    let mut steps = Vec::new();
    crate::decode::decode_in_steps(&path, 0, &mut || onward, &mut |step, last| {
        let picture = step.unwrap();
        let frame = &picture.frames[0];
        assert_eq!(picture.format, NAME);
        steps.push((
            (frame.width, frame.height),
            frame.pixel(0, 0)[2] > 150,
            last,
        ));
    });
    steps
}

/// U11c: a RAW's preview first, at once; the codecs' larger picture after it, when still wanted.
#[cfg(windows)]
#[test]
fn a_raw_comes_as_its_preview_then_its_full_picture() {
    let file = codecs_and_preview((40, 30), (24, 16));
    assert_eq!(
        steps_of("large.nef", &file, true),
        [((24, 16), false, false), ((40, 30), true, true)]
    );
    assert_eq!(
        steps_of("large.nef", &file, false),
        [((24, 16), false, false)],
        "no longer wanted: the preview alone"
    );
    let same = codecs_and_preview((24, 16), (24, 16));
    assert_eq!(
        steps_of("same.nef", &same, true),
        [((24, 16), false, false)],
        "the codecs' no larger: the preview stays"
    );
}

/// U11c: a RAW the codecs reject shows its preview; one without a preview and any other picture come
/// in one step.
#[test]
fn pictures_without_a_preview_come_in_one_step() {
    assert_eq!(
        steps_of("shot.cr2", &raw_file(1), true),
        [((24, 16), false, false)]
    );
    let png = {
        let mut out = Cursor::new(Vec::new());
        let picture = RgbImage::from_pixel(3, 2, Rgb([0, 0, 255]));
        picture.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    };
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("a.png");
    std::fs::write(&path, &png).unwrap();
    let mut steps = Vec::new();
    crate::decode::decode_in_steps(
        &path,
        0,
        &mut || panic!("no second step"),
        &mut |step, last| {
            steps.push((step.map(|p| p.width()), last));
        },
    );
    assert_eq!(steps, [(Ok(3), true)]);
    let mut file = tiff_head(1);
    file.extend_from_slice(&lossless());
    let path = temp.path().join("bare.nef");
    std::fs::write(&path, file).unwrap();
    let mut failed = Vec::new();
    crate::decode::decode_in_steps(&path, 0, &mut || true, &mut |step, last| {
        failed.push((step.is_err(), last));
    });
    assert_eq!(failed, [(true, true)]);
}

/// Review of U11c: a full picture lying on its side against its preview is turned as the head says;
/// none told, it stays.
#[test]
fn a_full_picture_is_turned_as_the_head_says() {
    let frame = Frame {
        width: 3,
        height: 2,
        rgba: (0..24).collect(),
        delay: 0,
    };
    let turned_frame = turned(frame.clone(), Some(Orientation::Rotate90)).unwrap();
    assert_eq!((turned_frame.width, turned_frame.height), (2, 3));
    assert_eq!(turned(frame.clone(), None), Some(frame));
}

/// The RAW formats' names and heads.
#[test]
fn raws_are_known_by_name_and_head() {
    assert!(is_raw(Path::new("a/b.NEF")) && is_raw(Path::new("x.dng")));
    assert!(!is_raw(Path::new("x.jpg")) && !is_raw(Path::new("nef")));
    for head in [
        &b"MM\0*\0\0\0\x08"[..],
        b"IIRO\x08\0\0\0",
        b"IIU\0\x08\0\0\0",
        b"FUJIFILMCCD-RAW ",
        b"\0\0\0\x18ftypcrx \0\0\0\x01",
        b"II\x1a\0\0\0HEAPCCDR",
    ] {
        assert!(head_is_raw(head), "{head:?}");
    }
    assert!(!head_is_raw(b"\x89PNG\r\n\x1a\n") && !head_is_raw(b"II"));
}
