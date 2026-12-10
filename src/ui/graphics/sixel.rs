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

/// The palette's colours of the rows `rows` of `width` x `height` RGBA pixels, on `backdrop`.
fn indexes_of(
    (width, rows): (usize, std::ops::Range<usize>),
    rgba: &[u8],
    backdrop: [u8; 3],
) -> Vec<u8> {
    let pixel = |x: usize, y: usize| {
        let at = (y * width + x) * 4;
        rgba.get(at..at + 4)
            .map_or([0; 4], |p| [p[0], p[1], p[2], p[3]])
    };
    rows.flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| u8::try_from(index_of(over(pixel(x, y), backdrop), x, y)).unwrap_or(0))
        .collect()
}

/// The bands of six rows of `indexes` (`width` of them a row) as sixel, each ended by `-`.
fn bands_of(width: usize, indexes: &[u8]) -> String {
    let mut out = String::new();
    for band in indexes.chunks(width * 6) {
        let mut colours: Vec<Option<Vec<u8>>> = vec![None; COLORS];
        for (row, line) in band.chunks(width).enumerate() {
            for (x, &index) in line.iter().enumerate() {
                colours[usize::from(index)].get_or_insert_with(|| vec![0; width])[x] |= 1 << row;
            }
        }
        let mut first = true;
        for (index, bits) in colours.iter().enumerate() {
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
    out
}

/// `width` x `height` RGBA pixels as sixel, on `backdrop` where they are transparent; made by the
/// processor's cores at once, a share of the bands each (U11b: a window's picture took 50 ms on one).
pub fn encode((width, height): (usize, usize), rgba: &[u8], backdrop: [u8; 3]) -> Vec<u8> {
    let mut out = format!("\x1bP0;1;0q\"1;1;{width};{height}");
    if width > 0 && height > 0 {
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let bands = height.div_ceil(6);
        let share = bands.div_ceil(cores.clamp(1, bands)) * 6;
        let parts: Vec<(Vec<u8>, String)> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..height)
                .step_by(share)
                .map(|top| {
                    scope.spawn(move || {
                        let rows = top..(top + share).min(height);
                        let indexes = indexes_of((width, rows), rgba, backdrop);
                        let text = bands_of(width, &indexes);
                        (indexes, text)
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
                .collect()
        });
        let mut used = [false; COLORS];
        for (indexes, _) in &parts {
            for &index in indexes {
                used[usize::from(index)] = true;
            }
        }
        for (index, _) in used.iter().enumerate().filter(|(_, on)| **on) {
            let [red, green, blue] = percent_of(index);
            let _ = write!(out, "#{index};2;{red};{green};{blue}");
        }
        for (_, text) in &parts {
            out.push_str(text);
        }
    }
    out.push_str("\x1b\\");
    out.into_bytes()
}

#[cfg(test)]
#[path = "sixel_tests.rs"]
mod tests;
