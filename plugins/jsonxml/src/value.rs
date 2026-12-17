//! What a node writes out as a file, and the line of it the description column shows: a JSON string
//! unescaped, XML text with its references read, an attribute's value; a folder (and a number, a literal,
//! a comment) as the source has it.

use std::io;

use crate::json;
use crate::source::Opened;
use crate::tree::{Kind, Node};
use crate::xml;

/// How much of a value the description column reads.
const PREVIEW_BYTES: u64 = 512;
/// How many characters of it it shows.
pub const PREVIEW_CHARS: usize = 256;

/// A node's bytes as a file.
pub enum Output {
    /// The source's bytes from, to: read where they are.
    Raw(u64, u64),
    /// Made from the source's.
    Made(Vec<u8>),
}

/// The bytes `node` writes out (a value made from the source's is read whole).
pub fn output(opened: &mut Opened, node: &Node) -> io::Result<Output> {
    Ok(match node.kind {
        Kind::Attribute => Output::Made(node.value.as_deref().unwrap_or_default().into()),
        Kind::Str | Kind::Leaf | Kind::Text => Output::Made(decode(
            node.kind,
            &opened.bytes(node.start, node.end - node.start)?,
        )),
        _ => Output::Raw(node.start, node.end),
    })
}

/// `raw`, the source's bytes of a node of `kind` (maybe cut), as it writes them out.
fn decode(kind: Kind, raw: &[u8]) -> Vec<u8> {
    match kind {
        Kind::Str => json::unescape(raw),
        Kind::Leaf | Kind::Text => xml::text_of(raw),
        _ => raw.to_vec(),
    }
}

/// Up to `buffer.len()` bytes of `output` from `offset`: how many.
pub fn read(
    opened: &mut Opened,
    output: &Output,
    offset: u64,
    buffer: &mut [u8],
) -> io::Result<usize> {
    let wanted = u64::try_from(buffer.len()).unwrap_or(u64::MAX);
    let bytes = match output {
        Output::Raw(start, end) => {
            let from = start.saturating_add(offset).min(*end);
            opened.bytes(from, wanted.min(end - from))?
        }
        Output::Made(data) => {
            let from = usize::try_from(offset)
                .unwrap_or(usize::MAX)
                .min(data.len());
            let to = from.saturating_add(buffer.len()).min(data.len());
            data[from..to].to_vec()
        }
    };
    buffer[..bytes.len()].copy_from_slice(&bytes);
    Ok(bytes.len())
}

/// The line the description column shows for the file `node`: its value's start on one line.
pub fn preview(opened: &mut Opened, node: &Node) -> String {
    let made;
    let bytes = match node.kind {
        Kind::Attribute => node.value.as_deref().unwrap_or_default().as_bytes(),
        _ => {
            let len = (node.end - node.start).min(PREVIEW_BYTES);
            let raw = opened.bytes(node.start, len).unwrap_or_default();
            made = decode(node.kind, &raw);
            &made
        }
    };
    one_line(&String::from_utf8_lossy(bytes), PREVIEW_CHARS)
}

/// `text` on one line (line ends and other controls as blanks, runs of blanks as one), cut at `chars`.
pub fn one_line(text: &str, chars: usize) -> String {
    let mut out = String::new();
    let mut blank = false;
    let mut count = 0;
    for ch in text.trim().chars() {
        let space = ch.is_whitespace() || ch.is_control();
        if space && blank {
            continue;
        }
        blank = space;
        out.push(if space { ' ' } else { ch });
        count += 1;
        if count >= chars {
            break;
        }
    }
    out
}

#[cfg(test)]
#[path = "value_tests.rs"]
mod tests;
