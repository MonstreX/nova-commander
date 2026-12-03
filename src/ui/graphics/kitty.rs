//! A picture by kitty's graphics protocol (kitty, WezTerm, Ghostty): its RGBA sent once in base64,
//! in chunks of at most 4096 characters, shown over a rectangle of cells under an id of its own;
//! deleted by that id.

use std::fmt::Write as _;

/// The most base64 characters in one escape.
const CHUNK: usize = 4096;
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `bytes` in base64, padded.
pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let at = |n: usize| u32::from(group.get(n).copied().unwrap_or(0));
        let triple = (at(0) << 16) | (at(1) << 8) | at(2);
        for (n, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if n <= group.len() {
                let six = usize::try_from((triple >> shift) & 63).unwrap_or(0);
                out.push(char::from(ALPHABET[six]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The escapes that show `width` x `height` RGBA pixels over `cols` x `rows` cells from the cursor,
/// as image `id`; the cursor left where it was.
pub fn encode(
    (width, height): (u32, u32),
    rgba: &[u8],
    (cols, rows): (u16, u16),
    id: u32,
) -> Vec<u8> {
    let data = base64(rgba);
    let chunks: Vec<&str> = data
        .as_bytes()
        .chunks(CHUNK)
        .map(|chunk| std::str::from_utf8(chunk).unwrap_or(""))
        .collect();
    let mut out = String::with_capacity(data.len() + chunks.len() * 16 + 64);
    for (n, chunk) in chunks.iter().enumerate() {
        let more = u8::from(n + 1 < chunks.len());
        if n == 0 {
            let _ = write!(
                out,
                "\x1b_Ga=T,f=32,s={width},v={height},c={cols},r={rows},i={id},q=2,C=1,m={more};{chunk}\x1b\\"
            );
        } else {
            let _ = write!(out, "\x1b_Gm={more};{chunk}\x1b\\");
        }
    }
    out.into_bytes()
}

/// The escape that deletes image `id` and its placements.
pub fn delete(id: u32) -> Vec<u8> {
    format!("\x1b_Ga=d,d=I,i={id},q=2\x1b\\").into_bytes()
}

#[cfg(test)]
#[path = "kitty_tests.rs"]
mod tests;
