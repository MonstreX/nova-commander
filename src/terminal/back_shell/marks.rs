//! The back shell's marks in its output (far2l's `\033_far2l_...\007`): `ESC _ nc_<text> BEL`, an
//! application command no terminal shows, taken out of what goes to the screen; one may come split
//! between two reads.

const START: &[u8] = b"\x1b_nc_";
const END: u8 = 0x07;
/// A longer one is no mark of ours: it goes to the screen as it is.
const LONGEST: usize = 256;

/// The output in order: text for the screen, marks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(Vec<u8>),
    Mark(String),
}

/// The start of a mark the last read ended in.
#[derive(Debug, Default)]
pub struct Marks {
    pending: Vec<u8>,
}

impl Marks {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Piece> {
        let mut data = std::mem::take(&mut self.pending);
        data.extend_from_slice(bytes);
        let mut pieces = Vec::new();
        let mut text = Vec::new();
        let mut at = 0;
        while at < data.len() {
            match mark_at(&data[at..]) {
                Found::Mark(length, mark) => {
                    flush(&mut text, &mut pieces);
                    pieces.push(Piece::Mark(mark));
                    at += length;
                }
                Found::Partial => {
                    self.pending = data[at..].to_vec();
                    break;
                }
                Found::None => {
                    text.push(data[at]);
                    at += 1;
                }
            }
        }
        flush(&mut text, &mut pieces);
        pieces
    }
}

enum Found {
    /// A whole mark of this many bytes.
    Mark(usize, String),
    /// The start of one; the rest is still to come.
    Partial,
    None,
}

fn mark_at(rest: &[u8]) -> Found {
    if rest.first() != Some(&0x1B) {
        return Found::None;
    }
    if rest.len() < START.len() {
        return if START.starts_with(rest) {
            Found::Partial
        } else {
            Found::None
        };
    }
    if !rest.starts_with(START) {
        return Found::None;
    }
    let body = &rest[START.len()..];
    match body.iter().position(|byte| *byte == END) {
        Some(end) => Found::Mark(
            START.len() + end + 1,
            String::from_utf8_lossy(&body[..end]).into_owned(),
        ),
        None if body.len() < LONGEST => Found::Partial,
        None => Found::None,
    }
}

fn flush(text: &mut Vec<u8>, pieces: &mut Vec<Piece>) {
    if !text.is_empty() {
        pieces.push(Piece::Text(std::mem::take(text)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> Piece {
        Piece::Text(bytes.to_vec())
    }

    fn mark(text: &str) -> Piece {
        Piece::Mark(text.to_string())
    }

    #[test]
    fn marks_are_taken_out_of_the_text() {
        let pieces = Marks::default().feed(b"a\x1b_nc_x1\x07b\x1b[1mc\x1b_nc_e:0\x07");
        assert_eq!(
            pieces,
            [text(b"a"), mark("x1"), text(b"b\x1b[1mc"), mark("e:0")]
        );
    }

    #[test]
    fn a_mark_split_between_reads_is_one() {
        let mut marks = Marks::default();
        assert_eq!(marks.feed(b"out\x1b_n"), [text(b"out")]);
        assert_eq!(marks.feed(b"c_ab"), []);
        assert_eq!(marks.feed(b"c\x07tail"), [mark("abc"), text(b"tail")]);
        assert_eq!(marks.feed(b"\x1b"), []);
        assert_eq!(marks.feed(b"[0m"), [text(b"\x1b[0m")], "no mark after all");
    }

    #[test]
    fn what_never_ends_is_text() {
        let mut long = b"\x1b_nc_".to_vec();
        long.extend(std::iter::repeat_n(b'x', LONGEST));
        let pieces = Marks::default().feed(&long);
        assert_eq!(pieces, [Piece::Text(long)]);
    }
}
