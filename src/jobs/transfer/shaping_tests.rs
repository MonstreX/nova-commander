//! The text mode across pieces of any size, and the speed limit's waits.

use std::io::Cursor;

use super::*;

/// A reader that hands out at most `step` bytes at a time.
struct Trickle {
    data: Cursor<Vec<u8>>,
    step: usize,
}

impl Read for Trickle {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let end = buffer.len().min(self.step);
        self.data.read(&mut buffer[..end])
    }
}

fn read_all(text: Option<TextMode>, data: &[u8], step: usize, limit: u64) -> Vec<u8> {
    let inner = Box::new(Trickle {
        data: Cursor::new(data.to_vec()),
        step,
    });
    let mut reader = shaped(inner, text, limit, Arc::new(AtomicBool::new(false)));
    let mut out = Vec::new();
    reader.read_to_end(&mut out).unwrap();
    out
}

#[test]
fn a_download_writes_lf_as_crlf_and_keeps_a_crlf() {
    for step in [1, 2, 3, 64] {
        let down = read_all(Some(TextMode::new(true)), b"a\nb\r\nc\n\n", step, 0);
        assert_eq!(down, b"a\r\nb\r\nc\r\n\r\n", "pieces of {step}");
    }
}

#[test]
fn an_upload_writes_crlf_as_lf_and_keeps_a_lone_cr() {
    for step in [1, 2, 3, 64] {
        let up = read_all(Some(TextMode::new(false)), b"a\r\nb\rc\r\n\r", step, 0);
        assert_eq!(up, b"a\nb\rc\n\r", "pieces of {step}");
    }
    assert_eq!(read_all(Some(TextMode::new(false)), b"", 4, 0), b"");
}

/// A download's last CR is the server's own byte: nothing is added after it. An upload's CR before a
/// CRLF stays a lone CR.
#[test]
fn a_last_cr_comes_down_as_it_is_and_a_cr_before_crlf_goes_up() {
    for step in [1, 2, 64] {
        let down = read_all(Some(TextMode::new(true)), b"a\r", step, 0);
        assert_eq!(down, b"a\r", "pieces of {step}");
        let up = read_all(Some(TextMode::new(false)), b"a\r\r\nb", step, 0);
        assert_eq!(up, b"a\r\nb", "pieces of {step}");
    }
}

/// A read into no room reads nothing and ends nothing: the rest comes after it, converted.
#[test]
fn an_empty_read_ends_no_text() {
    let inner = Box::new(Cursor::new(b"a\nb\n".to_vec()));
    let stop = Arc::new(AtomicBool::new(false));
    let mut reader = shaped(inner, Some(TextMode::new(true)), 0, stop);
    assert_eq!(reader.read(&mut []).unwrap(), 0);
    let mut out = Vec::new();
    reader.read_to_end(&mut out).unwrap();
    assert_eq!(out, b"a\r\nb\r\n");
}

/// Text under a speed limit: the pieces the limit reads still convert across their edges.
#[test]
fn text_under_a_limit_converts_as_without() {
    let mut data = Vec::new();
    for _ in 0..600 {
        data.extend_from_slice(b"ab\r\n");
    }
    let up = read_all(Some(TextMode::new(false)), &data, 7, 1_000_000);
    assert_eq!(up, b"ab\n".repeat(600));
}

/// A fast limit's piece is a tenth of a second's bytes, but never past the largest.
#[test]
fn a_fast_limit_reads_at_most_the_largest_piece() {
    let fast = Throttle {
        limit: 100 * LARGEST_PIECE as u64,
        started: Instant::now(),
        sent: 0,
        stop: Arc::new(AtomicBool::new(false)),
    };
    assert_eq!(fast.piece(usize::MAX), LARGEST_PIECE);
    let middle = Throttle {
        limit: 5 * LARGEST_PIECE as u64,
        ..fast
    };
    assert_eq!(middle.piece(usize::MAX), LARGEST_PIECE / 2);
}

#[test]
fn without_text_or_limit_the_source_is_read_as_it_is() {
    let bytes = b"a\r\nb\n".to_vec();
    assert_eq!(read_all(None, &bytes, 2, 0), bytes);
}

#[test]
fn the_limit_holds_the_bytes_to_their_time_in_small_pieces() {
    let bytes = vec![7u8; 4000];
    let started = Instant::now();
    assert_eq!(read_all(None, &bytes, 100_000, 20_000), bytes);
    let elapsed = started.elapsed();
    assert!(elapsed >= Duration::from_millis(180), "{elapsed:?}");
    let throttle = Throttle {
        limit: 20_000,
        started,
        sent: 0,
        stop: Arc::new(AtomicBool::new(false)),
    };
    assert_eq!(throttle.piece(LARGEST_PIECE), 2000, "a tenth of a second's");
    let slow = Throttle {
        limit: 10,
        ..throttle
    };
    assert_eq!(slow.piece(LARGEST_PIECE), SMALLEST_PIECE);
    assert_eq!(slow.piece(10), 10, "never more than asked for");
}

#[test]
fn a_stop_ends_the_wait() {
    let stop = Arc::new(AtomicBool::new(true));
    let inner = Box::new(Cursor::new(vec![1u8; 10_000]));
    let mut reader = shaped(inner, None, 1, stop);
    let started = Instant::now();
    let mut out = Vec::new();
    reader.read_to_end(&mut out).unwrap();
    assert_eq!(out.len(), 10_000);
    assert!(started.elapsed() < Duration::from_secs(2));
}
