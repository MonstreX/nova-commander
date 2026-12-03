//! A picture as sixel (DEC's VT340 graphics, Windows Terminal's, foot's, mlterm's): its pixels put on
//! a backdrop colour where they are transparent, then to a palette of 252 colours (6 reds, 7 greens, 6
//! blues) with an ordered 4 x 4 dither, then in bands of six rows, each colour of a band one run of
//! sixels with repeats as `!n`.

use std::fmt::Write as _;

/// The cube's levels of red, green and blue.
const REDS: u32 = 6;
const GREENS: u32 = 7;
const BLUES: u32 = 6;
const COLORS: usize = (REDS * GREENS * BLUES) as usize;

/// Bayer's 4 x 4 thresholds, from 0 to 15.
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// `value` to one of `levels`, nudged by the dither's `threshold` (0 to 15).
fn level(value: u8, levels: u32, threshold: u8) -> u32 {
    let step = 255.0 / f64::from(levels - 1);
    let nudged = f64::from(value) + (f64::from(threshold) / 16.0 - 0.5 + 1.0 / 32.0) * step;
    // In range by the clamp: a level from 0 to `levels - 1`.
    let level = (nudged / step).round().clamp(0.0, f64::from(levels - 1));
    level as u32
}

/// The palette's colour of the pixel `rgb` at `x`, `y`.
fn index_of([red, green, blue]: [u8; 3], x: usize, y: usize) -> usize {
    let threshold = BAYER[y % 4][x % 4];
    let at = level(red, REDS, threshold) * GREENS * BLUES
        + level(green, GREENS, threshold) * BLUES
        + level(blue, BLUES, threshold);
    at as usize
}

/// The palette's colour `index` in percent, as sixel gives them.
fn percent_of(index: usize) -> [u32; 3] {
    let index = u32::try_from(index).unwrap_or(0);
    let scale = |level: u32, levels: u32| level * 100 / (levels - 1);
    [
        scale(index / (GREENS * BLUES), REDS),
        scale(index / BLUES % GREENS, GREENS),
        scale(index % BLUES, BLUES),
    ]
}

/// A pixel of RGBA on `backdrop` where it is transparent.
pub fn over([red, green, blue, alpha]: [u8; 4], backdrop: [u8; 3]) -> [u8; 3] {
    let mix = |top: u8, under: u8| {
        let (top, under, alpha) = (u32::from(top), u32::from(under), u32::from(alpha));
        u8::try_from((top * alpha + under * (255 - alpha) + 127) / 255).unwrap_or(u8::MAX)
    };
    [
        mix(red, backdrop[0]),
        mix(green, backdrop[1]),
        mix(blue, backdrop[2]),
    ]
}

/// A row of sixels, repeats as `!n`, the blank ones at its end left out.
fn put_run(out: &mut String, bits: &[u8]) {
    let end = bits.iter().rposition(|&b| b != 0).map_or(0, |at| at + 1);
    let mut at = 0;
    while at < end {
        let ch = char::from(63 + bits[at]);
        let count = bits[at..end].iter().take_while(|&&b| b == bits[at]).count();
        if count > 3 {
            let _ = write!(out, "!{count}{ch}");
        } else {
            out.extend(std::iter::repeat_n(ch, count));
        }
        at += count;
    }
}

/// `width` x `height` RGBA pixels as sixel, on `backdrop` where they are transparent.
pub fn encode((width, height): (usize, usize), rgba: &[u8], backdrop: [u8; 3]) -> Vec<u8> {
    let pixel = |x: usize, y: usize| {
        let at = (y * width + x) * 4;
        rgba.get(at..at + 4)
            .map_or([0; 4], |p| [p[0], p[1], p[2], p[3]])
    };
    let indexes: Vec<usize> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| index_of(over(pixel(x, y), backdrop), x, y))
        .collect();
    let mut used = [false; COLORS];
    for &index in &indexes {
        used[index] = true;
    }
    let mut out = format!("\x1bP0;1;0q\"1;1;{width};{height}");
    for (index, _) in used.iter().enumerate().filter(|(_, on)| **on) {
        let [red, green, blue] = percent_of(index);
        let _ = write!(out, "#{index};2;{red};{green};{blue}");
    }
    for top in (0..height).step_by(6) {
        let mut bands: Vec<Option<Vec<u8>>> = vec![None; COLORS];
        for row in 0..6.min(height - top) {
            for x in 0..width {
                let index = indexes[(top + row) * width + x];
                bands[index].get_or_insert_with(|| vec![0; width])[x] |= 1 << row;
            }
        }
        let mut first = true;
        for (index, bits) in bands.iter().enumerate() {
            let Some(bits) = bits else { continue };
            if !first {
                out.push('$');
            }
            first = false;
            let _ = write!(out, "#{index}");
            put_run(&mut out, bits);
        }
        out.push('-');
    }
    out.push_str("\x1b\\");
    out.into_bytes()
}

#[cfg(test)]
#[path = "sixel_tests.rs"]
mod tests;
