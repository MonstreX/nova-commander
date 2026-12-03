//! A TIFF's pages past the first (the `image` crate reads the first only): how many there are, and a
//! page's pixels as RGBA from its gray, RGB, palette-less, CMYK samples of 8 or 16 bits.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use tiff::ColorType;
use tiff::decoder::{Decoder, DecodingResult};

use crate::decode::Frame;

fn decoder(path: &Path) -> Option<Decoder<BufReader<File>>> {
    Decoder::new(BufReader::new(File::open(path).ok()?)).ok()
}

/// How many pages the TIFF at `path` has (0 when it cannot be read).
pub fn count(path: &Path) -> usize {
    let Some(mut decoder) = decoder(path) else {
        return 0;
    };
    let mut pages = 1;
    while decoder.more_images() && decoder.next_image().is_ok() {
        pages += 1;
    }
    pages
}

/// A sample as 8 bits.
fn samples(result: DecodingResult) -> Option<Vec<u8>> {
    match result {
        DecodingResult::U8(bytes) => Some(bytes),
        DecodingResult::U16(words) => Some(words.iter().map(|w| (w >> 8) as u8).collect()),
        _ => None,
    }
}

/// `samples` of `color` as RGBA, `None` for the colours not read.
pub fn to_rgba(color: ColorType, samples: &[u8]) -> Option<Vec<u8>> {
    let pixel = |chunk: &[u8]| -> [u8; 4] {
        match (color, chunk) {
            (ColorType::Gray(_), [g]) => [*g, *g, *g, 255],
            (ColorType::GrayA(_), [g, a]) => [*g, *g, *g, *a],
            (ColorType::RGB(_), [r, g, b]) => [*r, *g, *b, 255],
            (ColorType::RGBA(_), [r, g, b, a]) => [*r, *g, *b, *a],
            (ColorType::CMYK(_), [c, m, y, k]) => {
                let one = |v: u8| ((255 - u16::from(v)) * (255 - u16::from(*k)) / 255) as u8;
                [one(*c), one(*m), one(*y), 255]
            }
            _ => [0, 0, 0, 255],
        }
    };
    let channels = match color {
        ColorType::Gray(_) => 1,
        ColorType::GrayA(_) => 2,
        ColorType::RGB(_) => 3,
        ColorType::RGBA(_) | ColorType::CMYK(_) => 4,
        _ => return None,
    };
    Some(samples.chunks_exact(channels).flat_map(pixel).collect())
}

/// Page `page` (from 0) of the TIFF at `path`: its frame and the bits of its pixels.
pub fn page(path: &Path, page: usize) -> Result<(Vec<Frame>, u16), String> {
    let mut decoder = decoder(path).ok_or_else(|| "Cannot read the TIFF".to_string())?;
    decoder.seek_to_image(page).map_err(|e| e.to_string())?;
    let (width, height) = decoder.dimensions().map_err(|e| e.to_string())?;
    crate::decode::fits((width, height))?;
    let color = decoder.colortype().map_err(|e| e.to_string())?;
    let result = decoder.read_image().map_err(|e| e.to_string())?;
    let bits = match color {
        ColorType::Gray(b) => u16::from(b),
        ColorType::GrayA(b) => u16::from(b) * 2,
        ColorType::RGB(b) => u16::from(b) * 3,
        ColorType::RGBA(b) | ColorType::CMYK(b) => u16::from(b) * 4,
        _ => 0,
    };
    let rgba = samples(result)
        .and_then(|samples| to_rgba(color, &samples))
        .ok_or_else(|| format!("Unsupported colour type {color:?}"))?;
    let frame = Frame {
        width,
        height,
        rgba,
        delay: 0,
    };
    Ok((vec![frame], bits))
}
