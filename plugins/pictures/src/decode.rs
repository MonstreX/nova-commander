//! A picture decoded (PictureView's decoders through the `image` crate): its frames as RGBA - an
//! animation's (GIF, APNG, WebP) each with its delay, else one - a TIFF's pages, the format's name and
//! the bits of a pixel, how long it took.

use std::fs::File;
use std::io::{BufRead, BufReader, Cursor, Seek};
use std::path::Path;
use std::time::Instant;

use image::codecs::gif::GifDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader};

use crate::{ico, pages, raw};

/// The most an animation's frames take: past it the frames decoded so far play.
pub const FRAMES_BYTES: usize = 512 << 20;

/// The most a picture's RGBA takes (1 GiB, 268 megapixels): a larger one is not decoded, so its
/// allocation never fails inside the program (review C1).
pub const MOST_BYTES: u64 = 1 << 30;

/// `Err` naming the size when a `width` x `height` picture is past [`MOST_BYTES`].
pub fn fits((width, height): (u32, u32)) -> Result<(), String> {
    // Counted without wrapping (hardening: a TIFF head of 2^31 x 2^31 wrapped to nothing).
    let bytes = (u64::from(width) * u64::from(height)).checked_mul(4);
    if bytes.is_none_or(|bytes| bytes > MOST_BYTES) {
        return Err(format!("too large ({width}\u{d7}{height})"));
    }
    Ok(())
}

/// A frame: `width` x `height` pixels of red, green, blue and alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// How long it stays, in milliseconds (an animation's).
    pub delay: u32,
}

impl Frame {
    /// The pixel at `x`, `y`.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba
            .get(at..at + 4)
            .map_or([0; 4], |p| [p[0], p[1], p[2], p[3]])
    }
}

/// A page of a picture as decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// The format's name ("PNG", "JPEG").
    pub format: String,
    /// The frames: an animation's, else one.
    pub frames: Vec<Frame>,
    /// The page shown (from 0) and how many there are (a TIFF's; 1 for the others).
    pub page: usize,
    pub pages: usize,
    /// The bits of a pixel in the file.
    pub bits: u16,
    /// The decoding's time in milliseconds.
    pub millis: u64,
}

impl Picture {
    pub fn width(&self) -> u32 {
        self.frames.first().map_or(0, |f| f.width)
    }

    pub fn height(&self) -> u32 {
        self.frames.first().map_or(0, |f| f.height)
    }

    /// Several frames to play.
    pub fn animated(&self) -> bool {
        self.frames.len() > 1
    }
}

/// The format a file's bytes tell (its extension if they tell none); `None`: not a picture.
pub fn format_of(path: &Path) -> Option<ImageFormat> {
    let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    reader.format()
}

/// The format's name as the title shows it and the settings turn it off ("PNG", "OPENEXR").
pub fn name_of(format: ImageFormat) -> String {
    format!("{format:?}").to_uppercase()
}

fn reader(path: &Path) -> Result<BufReader<File>, String> {
    File::open(path)
        .map(BufReader::new)
        .map_err(|e| e.to_string())
}

/// The frames of an animation, `None` when the file is not one.
fn animation(path: &Path, format: ImageFormat) -> Result<Option<Vec<Frame>>, String> {
    let frames = match format {
        ImageFormat::Gif => GifDecoder::new(reader(path)?).map(|d| d.into_frames()),
        ImageFormat::Png => {
            let decoder = PngDecoder::new(reader(path)?).map_err(|e| e.to_string())?;
            if !decoder.is_apng().unwrap_or(false) {
                return Ok(None);
            }
            decoder.apng().map(AnimationDecoder::into_frames)
        }
        ImageFormat::WebP => {
            let decoder = WebPDecoder::new(reader(path)?).map_err(|e| e.to_string())?;
            if !decoder.has_animation() {
                return Ok(None);
            }
            Ok(decoder.into_frames())
        }
        _ => return Ok(None),
    };
    let frames = frames.map_err(|e| e.to_string())?;
    let mut kept = Vec::new();
    let mut bytes = 0;
    for frame in frames {
        let frame = frame.map_err(|e| e.to_string())?;
        let (numer, denom) = frame.delay().numer_denom_ms();
        let buffer = frame.into_buffer();
        bytes += buffer.as_raw().len();
        kept.push(Frame {
            width: buffer.width(),
            height: buffer.height(),
            delay: numer.checked_div(denom).unwrap_or(0),
            rgba: buffer.into_raw(),
        });
        if bytes >= FRAMES_BYTES {
            break;
        }
    }
    Ok((kept.len() > 1).then_some(kept))
}

/// A picture of one frame decoded by `reader` (its limits set here), turned as its EXIF says, and the
/// bits of its pixel.
fn single<R: BufRead + Seek>(mut reader: ImageReader<R>) -> Result<(Frame, u16), String> {
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MOST_BYTES);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    // A camera's or a phone's picture stands as its EXIF says (U8d; PictureView's GDI+ decoder
    // turns it too).
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    image.apply_orientation(orientation);
    let bits = image.color().bits_per_pixel();
    let rgba = image.into_rgba8();
    let frame = Frame {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
        delay: 0,
    };
    Ok((frame, bits))
}

/// Page `page` of the picture at `path` (a TIFF's; the others have one).
pub fn decode(path: &Path, page: usize) -> Result<Picture, String> {
    let started = Instant::now();
    // U10c: a RAW's head is TIFF's too; it is told by its name first.
    if raw::is_raw(path) {
        let (frame, bits) = raw::decode(path)?;
        return Ok(raw_picture(frame, bits, started));
    }
    let format = format_of(path).ok_or_else(|| "Unknown format".to_string())?;
    let pages = if format == ImageFormat::Tiff {
        pages::count(path).max(1)
    } else {
        1
    };
    let page = page.min(pages - 1);
    if let Some((size, _)) = described(path) {
        fits(size)?;
    }
    let (frames, bits) = if page > 0 {
        pages::page(path, page)?
    } else if let Some(frames) = animation(path, format)? {
        (frames, 32)
    } else {
        let reader = ImageReader::open(path)
            .and_then(ImageReader::with_guessed_format)
            .map_err(|e| e.to_string())?;
        let decoded = single(reader).or_else(|error| match format {
            // The ICO decoder takes a PNG icon of RGBA only (U8e): the largest PNG icon by itself.
            ImageFormat::Ico => ico::png_icon(path).ok_or(error).and_then(|png| {
                single(ImageReader::with_format(Cursor::new(png), ImageFormat::Png))
            }),
            _ => Err(error),
        })?;
        (vec![decoded.0], decoded.1)
    };
    Ok(Picture {
        format: name_of(format),
        frames,
        page,
        pages,
        bits,
        millis: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

/// U11c: page `page` of the picture at `path` handed to `put` as it comes, with whether it is the last
/// step: a RAW's embedded preview at once, then its full picture by the system's codecs when they give
/// a larger one and `onward()` (called between the steps) says it is still wanted; a RAW without a
/// preview and any other picture in one step.
pub fn decode_in_steps(
    path: &Path,
    page: usize,
    onward: &mut dyn FnMut() -> bool,
    put: &mut dyn FnMut(Result<Picture, String>, bool),
) {
    let started = Instant::now();
    let preview = raw::is_raw(path)
        .then(|| raw::preview_of(path).ok())
        .flatten();
    let Some((frame, bits)) = preview else {
        put(decode(path, page), true);
        return;
    };
    let size = (frame.width, frame.height);
    put(Ok(raw_picture(frame, bits, started)), false);
    if onward() {
        let started = Instant::now();
        if let Some((frame, bits)) = raw::finer(path, size) {
            put(Ok(raw_picture(frame, bits, started)), true);
        }
    }
}

fn raw_picture(frame: Frame, bits: u16, started: Instant) -> Picture {
    Picture {
        format: raw::NAME.to_string(),
        frames: vec![frame],
        page: 0,
        pages: 1,
        bits,
        millis: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    }
}

/// The decoder's description of a file without decoding it: its size, `None` when it is no picture.
pub fn dimensions(path: &Path) -> Option<(u32, u32)> {
    described(path).map(|(size, _)| size)
}

/// The size (as it stands: turned by its EXIF) and the bits of a pixel the file's head tells, `None`
/// when it is no picture.
pub fn described(path: &Path) -> Option<((u32, u32), u16)> {
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    // Only the head is read: its size is checked by `fits` before any decode.
    reader.no_limits();
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    let turned = matches!(
        decoder.orientation(),
        Ok(Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH)
    );
    let size = if turned {
        (height, width)
    } else {
        (width, height)
    };
    Some((size, decoder.color_type().bits_per_pixel()))
}

#[cfg(test)]
#[path = "decode_tests.rs"]
mod tests;
