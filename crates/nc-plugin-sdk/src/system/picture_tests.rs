use super::*;

/// A 2 x 1 BMP of 24 bits: a red pixel and a blue one (BMP's pixels blue first, each row padded to four
/// bytes).
fn bmp() -> Vec<u8> {
    let pixels: [u8; 8] = [0, 0, 255, 255, 0, 0, 0, 0];
    let mut file = Vec::new();
    file.extend_from_slice(b"BM");
    file.extend_from_slice(&62_u32.to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&54_u32.to_le_bytes());
    file.extend_from_slice(&40_u32.to_le_bytes());
    file.extend_from_slice(&2_i32.to_le_bytes());
    file.extend_from_slice(&1_i32.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&24_u16.to_le_bytes());
    file.extend_from_slice(&[0; 24]);
    file.extend_from_slice(&pixels);
    file
}

/// U10c: the system's codecs decode a file to RGBA at its size; what no codec reads is an error.
#[test]
fn the_systems_codecs_decode_a_picture_to_rgba() {
    let temp = tempfile::tempdir().unwrap();
    let picture = temp.path().join("two.bmp");
    std::fs::write(&picture, bmp()).unwrap();
    let (width, height, rgba) = system_picture(&picture).unwrap();
    assert_eq!((width, height), (2, 1));
    assert_eq!(rgba, [255, 0, 0, 255, 0, 0, 255, 255]);
    let text = temp.path().join("text.cr2");
    std::fs::write(&text, b"no picture at all").unwrap();
    assert!(system_picture(&text).is_err());
    assert!(system_picture(&temp.path().join("none.nef")).is_err());
}

/// The size refused when there is none or it is past the most.
#[test]
fn a_size_of_nothing_or_past_the_most_is_refused() {
    assert_eq!(rgba_size(2, 3).unwrap(), 24);
    assert!(rgba_size(0, 5).is_err());
    assert!(rgba_size((1 << 14) + 1, 1 << 14).is_err());
    assert_eq!(rgba_size(1 << 14, 1 << 14).unwrap(), 1 << 30);
}
