//! The picture shown put on the clipboard as a picture, not a file (the owner's friend, U10b: to paste it
//! in a chat as a screenshot is; PictureView has no such key): Ctrl+C or Ctrl+Ins, the page or the frame
//! shown at its own size, turned as EXIF says (as decoded), handed to the program in pixels and in PNG
//! (API 21). The title line says it was copied for a while; a failure is told in a message.

use std::time::Instant;

use image::ImageEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use nc_plugin_sdk::{Host, Message, Reply, msg};

use crate::decode::Frame;
use crate::window::PictureWindow;

/// How long the title line says the picture was copied, in milliseconds.
pub const NOTICE: u128 = 2000;

/// `frame` in PNG (fast compression: a camera's picture is copied in a moment); none when it does not
/// encode.
pub fn png_of(frame: &Frame) -> Option<Vec<u8>> {
    let mut png = Vec::new();
    let encoder =
        PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive);
    let color = image::ExtendedColorType::Rgba8;
    (encoder.write_image(&frame.rgba, frame.width, frame.height, color)).ok()?;
    Some(png)
}

impl PictureWindow {
    /// The frame on the screen decoded (not the picture before while the next decodes), if any.
    pub(crate) fn frame_shown(&self) -> Option<&Frame> {
        (self.state.picture()).and_then(|picture| picture.frames.get(self.frame))
    }

    /// Ctrl+C / Ctrl+Ins: the picture shown on the clipboard; nothing while none is decoded.
    pub(crate) fn copy_picture(&mut self, host: &Host) -> Reply {
        let Some(frame) = self.frame_shown() else {
            return Reply::default();
        };
        let put = png_of(frame).is_some_and(|png| {
            host.set_clipboard_picture(frame.width, frame.height, &frame.rgba, &png)
        });
        if !put {
            let text = msg!(CannotCopyPicture, "Cannot put the picture on the clipboard").text();
            host.show(&Message::new(msg!(Error, "Error").text(), &[text]).warning());
            return self.redraw();
        }
        let text = msg!(PictureCopied, "{0} copied to the clipboard").fill(&[&self.name()]);
        self.notice = Some((text, Instant::now()));
        self.redraw()
    }

    /// The notice of the title line while it lasts.
    pub(crate) fn notice_shown(&self) -> Option<&str> {
        let (text, since) = self.notice.as_ref()?;
        (since.elapsed().as_millis() < NOTICE).then_some(text.as_str())
    }

    /// The milliseconds left of the notice, for the next tick.
    pub(crate) fn notice_left(&self) -> Option<u32> {
        let (_, since) = self.notice.as_ref()?;
        let left = NOTICE.saturating_sub(since.elapsed().as_millis());
        Some(u32::try_from(left).unwrap_or(u32::MAX).max(1))
    }
}

#[cfg(test)]
#[path = "copy_tests.rs"]
mod tests;
