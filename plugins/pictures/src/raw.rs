//! A camera's RAW file (U10c, the owner's friend): decoded by the system's codecs where they are
//! installed (Windows' WIC, as PictureView shows RAW only through it), else the largest JPEG the camera
//! put in the file as its preview - every RAW format carries one (CR2, NEF, ARW, DNG, ORF, RW2, PEF,
//! RAF, CR3 ...), so Linux and a Windows without the codec show the picture too. No sensor data is
//! developed here (that would take LibRaw's LGPL or GPL code).

use std::cmp::Reverse;
use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegDecoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder};

use crate::decode::{self, Frame, MOST_BYTES};

/// The name the title shows and the settings turn off.
pub const NAME: &str = "RAW";

/// The RAW files' extensions (F3's and the quick view's masks, with `*.`).
pub const EXTENSIONS: [&str; 25] = [
    "3fr", "arw", "cr2", "cr3", "crw", "dcr", "dng", "erf", "iiq", "kdc", "mef", "mos", "mrw",
    "nef", "nrw", "orf", "pef", "raf", "raw", "rw2", "rwl", "sr2", "srf", "srw", "x3f",
];

/// The bits of a pixel told for a RAW: the picture shown is 8 bits a colour.
const BITS: u16 = 24;

/// Whether `path` is named as a RAW file.
pub fn is_raw(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Whether a file's first bytes are a RAW's: TIFF's (most; RW2's and ORF's own marks), Canon's CR3
/// (ISO media) and CRW, Fuji's RAF, Minolta's MRW, Sigma's X3F.
pub fn head_is_raw(head: &[u8]) -> bool {
    const HEADS: [&[u8]; 8] = [
        b"II*\0",
        b"MM\0*",
        b"IIRO",
        b"IIRS",
        b"IIU\0",
        b"FUJIFILM",
        b"\0MRM",
        b"FOVb",
    ];
    HEADS.iter().any(|mark| head.starts_with(mark))
        || head.get(4..12) == Some(b"ftypcrx ")
        || head.get(6..14) == Some(b"HEAPCCDR")
}

/// Whether the file at `path` is named as a RAW and its head is one's.
pub fn looks_raw(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0_u8; 16];
    is_raw(path)
        && std::fs::File::open(path)
            .and_then(|mut file| file.read_exact(&mut head))
            .is_ok()
        && head_is_raw(&head)
}

/// The RAW at `path` as a frame and the bits of its pixel: by the system's codecs, else its preview.
/// The codecs' picture is taken only when it fits and is not smaller than the largest preview: with
/// no RAW codec Windows' own TIFF decoder opens a NEF or a DNG and gives its first page, a thumbnail
/// (review of U10 B4).
pub fn decode(path: &Path) -> Result<(Frame, u16), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let area = |(width, height): (u32, u32)| u64::from(width) * u64::from(height);
    let largest = (jpegs(&bytes).iter())
        .map(|jpeg| area(jpeg.size))
        .max()
        .unwrap_or(0);
    if let Ok((width, height, rgba)) = nc_plugin_sdk::system::system_picture(path)
        && decode::fits((width, height)).is_ok()
        && area((width, height)) >= largest
    {
        let frame = Frame {
            width,
            height,
            rgba,
            delay: 0,
        };
        return Ok((frame, BITS));
    }
    preview(&bytes)
}

/// U11c's first step: the RAW at `path`'s embedded preview (Windows' viewer shows it at once too).
pub fn preview_of(path: &Path) -> Result<(Frame, u16), String> {
    preview(&std::fs::read(path).map_err(|e| e.to_string())?)
}

/// U11c's second step: the RAW at `path` by the system's codecs when it fits and is larger than the
/// preview of `than` pixels, none otherwise.
pub fn finer(path: &Path, than: (u32, u32)) -> Option<(Frame, u16)> {
    let area = |(width, height): (u32, u32)| u64::from(width) * u64::from(height);
    let (width, height, rgba) = nc_plugin_sdk::system::system_picture(path).ok()?;
    if decode::fits((width, height)).is_err() || area((width, height)) <= area(than) {
        return None;
    }
    let mut frame = Frame {
        width,
        height,
        rgba,
        delay: 0,
    };
    // Review of U11c: a codec that gives the sensor's picture unturned (a portrait shot lying on its
    // side) is turned as the RAW's head says, so it stands as its preview stood.
    if (width > height) != (than.0 > than.1) {
        frame = turned(
            frame,
            std::fs::read(path).ok().and_then(|b| orientation(&b)),
        )?;
    }
    Some((frame, BITS))
}

/// `frame` turned by `turn` (none: as it is).
fn turned(frame: Frame, turn: Option<Orientation>) -> Option<Frame> {
    let Some(turn) = turn else {
        return Some(frame);
    };
    let buffer = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba)?;
    let mut image = DynamicImage::ImageRgba8(buffer);
    image.apply_orientation(turn);
    let rgba = image.into_rgba8();
    Some(Frame {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
        delay: 0,
    })
}

/// The largest JPEG in a RAW's bytes that decodes, turned as its own EXIF says, else as the RAW's TIFF
/// head says.
pub fn preview(bytes: &[u8]) -> Result<(Frame, u16), String> {
    let mut found = jpegs(bytes);
    found.sort_by_key(|jpeg| Reverse(u64::from(jpeg.size.0) * u64::from(jpeg.size.1)));
    let mut error = "no picture in the RAW file".to_string();
    for jpeg in found {
        match jpeg_frame(&bytes[jpeg.start..jpeg.end], jpeg.size, || {
            orientation(bytes)
        }) {
            Ok(frame) => return Ok((frame, BITS)),
            Err(failed) => error = failed,
        }
    }
    Err(error)
}

fn jpeg_frame(
    jpeg: &[u8],
    size: (u32, u32),
    head: impl Fn() -> Option<Orientation>,
) -> Result<Frame, String> {
    decode::fits(size)?;
    let mut decoder = JpegDecoder::new(Cursor::new(jpeg)).map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MOST_BYTES);
    decoder.set_limits(limits).map_err(|e| e.to_string())?;
    let own = (decoder.orientation().ok()).filter(|turn| *turn != Orientation::NoTransforms);
    let turn = own.or_else(head).unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    image.apply_orientation(turn);
    let rgba = image.into_rgba8();
    Ok(Frame {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
        delay: 0,
    })
}

/// A JPEG found in a file's bytes: where it starts and ends, the size its frame header tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Jpeg {
    pub start: usize,
    pub end: usize,
    pub size: (u32, u32),
}

/// The JPEGs a decoder reads (baseline, extended, progressive) in `bytes`, each up to its end; one
/// inside another (an EXIF thumbnail) not looked for.
pub fn jpegs(bytes: &[u8]) -> Vec<Jpeg> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = find_start(bytes, at) {
        match jpeg_at(bytes, start) {
            Some(jpeg) => {
                at = jpeg.end;
                found.push(jpeg);
            }
            None => at = start + 1,
        }
    }
    found
}

/// The next `FF D8 FF` (a JPEG's start and its first marker) from `at`.
fn find_start(bytes: &[u8], at: usize) -> Option<usize> {
    let rest = bytes.get(at..)?;
    (rest.windows(3).position(|w| w == [0xFF, 0xD8, 0xFF])).map(|found| at + found)
}

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
}

/// The JPEG starting at `start`: its markers followed to its end; none when it is not one a decoder
/// reads (lossless or arithmetic coded: a RAW's sensor data) or it is cut.
fn jpeg_at(bytes: &[u8], start: usize) -> Option<Jpeg> {
    let mut at = start + 2;
    let mut size = None;
    loop {
        while bytes.get(at) == Some(&0xFF) && bytes.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        match marker {
            0xD9 => {
                let size = size?;
                return Some(Jpeg {
                    start,
                    end: at + 2,
                    size,
                });
            }
            0x01 | 0xD0..=0xD7 => {
                at += 2;
                continue;
            }
            0xC3 | 0xC5..=0xC7 | 0xC8..=0xCB | 0xCD..=0xCF => return None,
            _ => {}
        }
        let length = usize::from(be16(bytes, at + 2)?);
        if length < 2 {
            return None;
        }
        if matches!(marker, 0xC0..=0xC2) {
            let (height, width) = (be16(bytes, at + 5)?, be16(bytes, at + 7)?);
            if width == 0 || height == 0 {
                return None;
            }
            size = Some((u32::from(width), u32::from(height)));
        }
        at += 2 + length;
        if marker == 0xDA {
            at = scan_end(bytes, at)?;
        }
    }
}

/// The coded data's end from `at`: the first marker that is neither a stuffed `FF 00` nor a restart.
fn scan_end(bytes: &[u8], mut at: usize) -> Option<usize> {
    loop {
        at += bytes.get(at..)?.iter().position(|&b| b == 0xFF)?;
        match *bytes.get(at + 1)? {
            0x00 | 0xD0..=0xD7 | 0xFF => at += 1,
            _ => return Some(at),
        }
    }
}

/// The orientation a RAW's TIFF head (its first directory's tag 0x112) tells.
pub fn orientation(bytes: &[u8]) -> Option<Orientation> {
    let big = match bytes.get(..2)? {
        b"II" => false,
        b"MM" => true,
        _ => return None,
    };
    let read16 = |at: usize| {
        let pair = [*bytes.get(at)?, *bytes.get(at + 1)?];
        Some(if big {
            u16::from_be_bytes(pair)
        } else {
            u16::from_le_bytes(pair)
        })
    };
    let read32 = |at: usize| {
        let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if big {
            u32::from_be_bytes(four)
        } else {
            u32::from_le_bytes(four)
        })
    };
    let directory = usize::try_from(read32(4)?).ok()?;
    let count = usize::from(read16(directory)?);
    (0..count.min(512))
        .map(|entry| directory + 2 + entry * 12)
        .find(|&entry| read16(entry) == Some(0x112))
        .and_then(|entry| read16(entry + 8))
        .and_then(|value| Orientation::from_exif(u8::try_from(value).ok()?))
}

#[cfg(test)]
#[path = "raw_tests.rs"]
mod tests;
