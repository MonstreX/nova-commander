//! An icon file's PNG icon read by itself (U8e): the `image` crate's ICO decoder refuses a PNG icon
//! that is not RGBA ("The PNG is not in RGBA format": grey, palette, RGB ones, which Windows draws),
//! so the largest PNG icon of the file's directory is decoded as the PNG it is.

use std::io::Read;
use std::path::Path;

/// The most of an icon file read.
const MOST: u64 = 64 << 20;

/// A PNG's first bytes.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The bytes of the largest PNG icon of the icon (or cursor) file at `path`; none when it has none.
pub fn png_icon(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MOST)
        .read_to_end(&mut bytes)
        .ok()?;
    largest_png(&bytes).map(<[u8]>::to_vec)
}

/// The largest PNG icon in an icon file's `bytes` (its directory's entries: a side of 0 is 256).
pub fn largest_png(bytes: &[u8]) -> Option<&[u8]> {
    let head = bytes.get(..6)?;
    if head[..2] != [0, 0] || !matches!(head[2..4], [1, 0] | [2, 0]) {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([head[4], head[5]]));
    let word = |at: usize| -> Option<usize> {
        let field = bytes.get(at..at + 4)?;
        usize::try_from(u32::from_le_bytes([field[0], field[1], field[2], field[3]])).ok()
    };
    (0..count)
        .filter_map(|index| {
            let at = 6 + index * 16;
            let entry = bytes.get(at..at + 16)?;
            let side = |byte: u8| if byte == 0 { 256 } else { u32::from(byte) };
            let area = side(entry[0]) * side(entry[1]);
            let (size, offset) = (word(at + 8)?, word(at + 12)?);
            let data = bytes.get(offset..offset.checked_add(size)?)?;
            data.starts_with(PNG).then_some((area, data))
        })
        .max_by_key(|(area, _)| *area)
        .map(|(_, data)| data)
}

#[cfg(test)]
#[path = "ico_tests.rs"]
mod tests;
