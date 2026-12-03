//! What a copy to or from a server does to a file's bytes besides copying them (ADR-0037, its plugin's
//! transfer settings): WinSCP's text mode (`TFileBuffer::Convert`, the server's LF as Windows' CRLF
//! coming down and back going up) and its speed limit (`CPSLimit`: a piece waited after when the file
//! went faster). Both shape the source as it is read, so a copy read back is compared with what was
//! written.

use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The longest wait between two looks at the stop.
const WAIT_SLICE: Duration = Duration::from_millis(50);
/// The smallest piece read under a speed limit, the largest at all.
const SMALLEST_PIECE: usize = 1024;
const LARGEST_PIECE: usize = 1024 * 1024;

/// The text mode's conversion of a file, across its pieces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TextMode {
    /// A download's: LF as CRLF (a CRLF kept); an upload's: CRLF as LF.
    to_crlf: bool,
    /// The last byte given was CR (a download), or a CR is held until the next byte (an upload).
    after_cr: bool,
}

impl TextMode {
    pub(super) fn new(download: bool) -> Self {
        Self {
            to_crlf: download,
            after_cr: false,
        }
    }

    /// The bytes to write for the next piece `data`, added to `out`.
    fn convert(&mut self, data: &[u8], out: &mut Vec<u8>) {
        for &byte in data {
            if self.to_crlf {
                if byte == b'\n' && !self.after_cr {
                    out.push(b'\r');
                }
                out.push(byte);
                self.after_cr = byte == b'\r';
                continue;
            }
            if self.after_cr && byte != b'\n' {
                out.push(b'\r');
            }
            self.after_cr = byte == b'\r';
            if !self.after_cr {
                out.push(byte);
            }
        }
    }

    /// The bytes still held at the file's end: an upload's last CR.
    fn finish(&mut self, out: &mut Vec<u8>) {
        if !self.to_crlf && self.after_cr {
            out.push(b'\r');
        }
        self.after_cr = false;
    }
}

/// A speed limit of a file: bytes a second.
struct Throttle {
    limit: u64,
    started: Instant,
    sent: u64,
    stop: Arc<AtomicBool>,
}

impl Throttle {
    /// `bytes` more sent: waited until the file goes no faster than the limit, or the copy stops.
    fn pace(&mut self, bytes: usize) {
        self.sent += bytes as u64;
        let due = Duration::from_secs_f64(self.sent as f64 / self.limit as f64);
        while !self.stop.load(Ordering::Relaxed) {
            let left = due.saturating_sub(self.started.elapsed());
            if left.is_zero() {
                return;
            }
            std::thread::sleep(left.min(WAIT_SLICE));
        }
    }

    /// A piece small enough to keep the waits short: a tenth of a second's bytes.
    fn piece(&self, wanted: usize) -> usize {
        let tenth = usize::try_from(self.limit / 10).unwrap_or(LARGEST_PIECE);
        wanted.min(tenth.clamp(SMALLEST_PIECE, LARGEST_PIECE))
    }
}

/// A source read as the copy writes it.
struct Shaped {
    inner: Box<dyn Read + Send>,
    text: Option<TextMode>,
    throttle: Option<Throttle>,
    /// Converted bytes not yet handed out, from `at` on.
    pending: Vec<u8>,
    at: usize,
    ended: bool,
}

/// `inner` read through the text mode, when given, at most `limit` bytes a second (0: no limit); the
/// waits end when `stop` is set.
pub(super) fn shaped(
    inner: Box<dyn Read + Send>,
    text: Option<TextMode>,
    limit: u64,
    stop: Arc<AtomicBool>,
) -> Box<dyn Read + Send> {
    if text.is_none() && limit == 0 {
        return inner;
    }
    let throttle = (limit > 0).then(|| Throttle {
        limit,
        started: Instant::now(),
        sent: 0,
        stop,
    });
    Box::new(Shaped {
        inner,
        text,
        throttle,
        pending: Vec::new(),
        at: 0,
        ended: false,
    })
}

impl Shaped {
    fn piece(&self, wanted: usize) -> usize {
        self.throttle
            .as_ref()
            .map_or(wanted, |throttle| throttle.piece(wanted))
    }

    fn pace(&mut self, bytes: usize) {
        if let Some(throttle) = &mut self.throttle {
            throttle.pace(bytes);
        }
    }

    /// The next piece of the source converted into `pending`.
    fn refill(&mut self, text: &mut TextMode, wanted: usize) -> io::Result<()> {
        let mut raw = vec![0u8; self.piece(wanted)];
        let read = self.inner.read(&mut raw)?;
        self.pending.clear();
        self.at = 0;
        if read == 0 {
            self.ended = true;
            text.finish(&mut self.pending);
        } else {
            text.convert(&raw[..read], &mut self.pending);
        }
        Ok(())
    }
}

impl Read for Shaped {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let Some(mut text) = self.text else {
            let wanted = self.piece(buffer.len());
            let read = self.inner.read(&mut buffer[..wanted])?;
            self.pace(read);
            return Ok(read);
        };
        while self.at == self.pending.len() && !self.ended {
            let refilled = self.refill(&mut text, buffer.len());
            self.text = Some(text);
            refilled?;
        }
        let count = buffer.len().min(self.pending.len() - self.at);
        buffer[..count].copy_from_slice(&self.pending[self.at..self.at + count]);
        self.at += count;
        self.pace(count);
        Ok(count)
    }
}

#[cfg(test)]
#[path = "shaping_tests.rs"]
mod tests;
