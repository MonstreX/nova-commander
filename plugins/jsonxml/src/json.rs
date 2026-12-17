//! A JSON document parsed into the panel's tree (JSON Browser's RapidJSON, its relaxed syntax: comments
//! `//` and `/* */`, a comma before `}` or `]`), as it is read: the values are not kept, only where each
//! one is. Objects and arrays nest without a limit (no recursion).

use nc_plugin_sdk::{Msg, msg};

use crate::scan::{Failure, Scan};
use crate::source::Source;
use crate::tree::{Format, Kind, Node, Tree, key_name, unique_names};

pub const EMPTY: Msg = msg!(ParseEmpty, "The JSON document is empty");
const ROOT_NOT_SINGULAR: Msg = msg!(
    ParseRootNotSingular,
    "The document root must not be followed by other values"
);
const INVALID_VALUE: Msg = msg!(ParseInvalidValue, "Invalid value");
const MISS_NAME: Msg = msg!(ParseMissName, "Missing a name for object member");
const MISS_COLON: Msg = msg!(
    ParseMissColon,
    "Missing a colon after a name of object member"
);
const MISS_COMMA_OBJECT: Msg = msg!(
    ParseMissCommaObject,
    "Missing a comma or '}' after an object member"
);
const MISS_COMMA_ARRAY: Msg = msg!(
    ParseMissCommaArray,
    "Missing a comma or ']' after an array element"
);
const BAD_HEX: Msg = msg!(
    ParseBadHex,
    "Incorrect hex digit after \\u escape in string"
);
const BAD_ESCAPE: Msg = msg!(ParseBadEscape, "Invalid escape character in string");
const MISS_QUOTE: Msg = msg!(ParseMissQuote, "Missing a closing quotation mark in string");
const BAD_COMMENT: Msg = msg!(ParseBadComment, "Unfinished comment");

/// Where the parse is.
#[derive(Clone, Copy)]
enum Want {
    /// Just after `{` or `[`: a member or the end.
    First,
    /// A member (after a comma).
    Member,
    /// After a value: a comma or the end.
    After,
}

/// An object or array not closed yet.
struct Open {
    node: usize,
    array: bool,
}

/// The document of `source` as a tree; `tick` told how many bytes are read, false stopping it.
pub fn parse(source: Source, tick: &mut dyn FnMut(u64) -> bool) -> Result<Tree, Failure> {
    let mut nodes = Vec::new();
    {
        let mut scan = Scan::new(source.reader()?, tick);
        space(&mut scan)?;
        match scan.peek()? {
            Some(b'{' | b'[') => {}
            None => return scan.bad(EMPTY),
            Some(_) => return Err(Failure::NoFolder),
        }
        walk(&mut scan, &mut nodes)?;
        space(&mut scan)?;
        if scan.peek()?.is_some() {
            return scan.bad(ROOT_NOT_SINGULAR);
        }
    }
    Ok(Tree {
        format: Format::Json,
        source,
        nodes,
    })
}

fn walk(scan: &mut Scan, nodes: &mut Vec<Node>) -> Result<(), Failure> {
    let mut stack = Vec::new();
    let mut want = value(scan, nodes, &mut stack, (String::new(), None))?;
    while let Some(top) = stack.last() {
        let (node, array) = (top.node, top.array);
        want = match want {
            Want::First => {
                space(scan)?;
                if scan.peek()? == Some(closer(array)) {
                    close(scan, nodes, &mut stack);
                    Want::After
                } else {
                    member(scan, nodes, &mut stack, (node, array))?
                }
            }
            Want::Member => member(scan, nodes, &mut stack, (node, array))?,
            Want::After => after(scan, nodes, &mut stack, array)?,
        };
    }
    Ok(())
}

fn closer(array: bool) -> u8 {
    if array { b']' } else { b'}' }
}

/// A member of the object or array `node`: an object's key and colon, then the value.
fn member(
    scan: &mut Scan,
    nodes: &mut Vec<Node>,
    stack: &mut Vec<Open>,
    (node, array): (usize, bool),
) -> Result<Want, Failure> {
    space(scan)?;
    let name = if array {
        (nodes[node].children.len().to_string(), None)
    } else {
        if scan.peek()? != Some(b'"') {
            return scan.bad(MISS_NAME);
        }
        let (_, key) = string(scan, true)?;
        space(scan)?;
        if scan.peek()? != Some(b':') {
            return scan.bad(MISS_COLON);
        }
        scan.bump();
        space(scan)?;
        let name = key_name(&key);
        let key = (name != key).then(|| key.into_boxed_str());
        (name, key)
    };
    value(scan, nodes, stack, name)
}

/// A node named `name`, with its key when the name is another.
fn named((name, key): Named, kind: Kind, start: u64) -> Node {
    Node {
        key,
        ..Node::new(name, kind, start)
    }
}

/// The panel's name of a value and its key in the document when that is another.
type Named = (String, Option<Box<str>>);

/// After a value: a comma (a closer may follow it), or the closer.
fn after(
    scan: &mut Scan,
    nodes: &mut [Node],
    stack: &mut Vec<Open>,
    array: bool,
) -> Result<Want, Failure> {
    space(scan)?;
    match scan.peek()? {
        Some(b',') => {
            scan.bump();
            space(scan)?;
            if scan.peek()? == Some(closer(array)) {
                close(scan, nodes, stack);
                return Ok(Want::After);
            }
            Ok(Want::Member)
        }
        Some(byte) if byte == closer(array) => {
            close(scan, nodes, stack);
            Ok(Want::After)
        }
        _ if array => scan.bad(MISS_COMMA_ARRAY),
        _ => scan.bad(MISS_COMMA_OBJECT),
    }
}

/// The closer taken: the object or array ends there.
fn close(scan: &mut Scan, nodes: &mut [Node], stack: &mut Vec<Open>) {
    scan.bump();
    if let Some(open) = stack.pop() {
        let node = &mut nodes[open.node];
        node.end = scan.pos;
        node.size = node.end - node.start;
        if !open.array {
            let children = std::mem::take(&mut nodes[open.node].children);
            nodes[open.node].sorted = unique_names(nodes, &children, Format::Json);
            nodes[open.node].children = children;
        }
    }
}

/// A value named `name` in the object or array on top of `stack`: a scalar kept whole, an object or
/// array opened.
fn value(
    scan: &mut Scan,
    nodes: &mut Vec<Node>,
    stack: &mut Vec<Open>,
    name: Named,
) -> Result<Want, Failure> {
    let start = scan.pos;
    let (kind, size) = match scan.peek()? {
        Some(open @ (b'{' | b'[')) => {
            scan.bump();
            let kind = if open == b'[' {
                Kind::Array
            } else {
                Kind::Object
            };
            let node = add(nodes, stack, named(name, kind, start));
            stack.push(Open {
                node,
                array: open == b'[',
            });
            return Ok(Want::First);
        }
        Some(b'"') => (Kind::Str, string(scan, false)?.0),
        Some(_) => (Kind::Plain, plain(scan)?),
        None => return scan.bad(INVALID_VALUE),
    };
    let mut node = named(name, kind, start);
    node.end = scan.pos;
    node.size = size;
    add(nodes, stack, node);
    Ok(Want::After)
}

/// `node` added, a child of the object or array on top of `stack`: its index.
fn add(nodes: &mut Vec<Node>, stack: &[Open], node: Node) -> usize {
    let index = nodes.len();
    nodes.push(node);
    if let Some(parent) = stack.last() {
        nodes[parent.node].children.push(index);
    }
    index
}

/// A number, `true`, `false` or `null`: its length.
fn plain(scan: &mut Scan) -> Result<u64, Failure> {
    let start = scan.pos;
    let mut text = Vec::new();
    while let Some(byte) = scan.peek()? {
        if !(byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'+' | b'.')) {
            break;
        }
        if text.len() < 8 {
            text.push(byte);
        }
        scan.bump();
    }
    let number = text
        .first()
        .is_some_and(|first| first.is_ascii_digit() || matches!(first, b'-' | b'+' | b'.'))
        && text.iter().any(u8::is_ascii_digit);
    let literal = matches!(text.as_slice(), b"true" | b"false" | b"null");
    if (number || literal) && scan.pos > start {
        return Ok(scan.pos - start);
    }
    Err(Failure::Bad {
        offset: start,
        what: INVALID_VALUE,
    })
}

/// A string from its quote: the bytes of its text unescaped, and (`keep`) the text.
fn string(scan: &mut Scan, keep: bool) -> Result<(u64, String), Failure> {
    scan.bump();
    let mut size = 0u64;
    let mut kept = Vec::new();
    loop {
        let Some(byte) = scan.take()? else {
            return scan.bad(MISS_QUOTE);
        };
        let piece = match byte {
            b'"' => break,
            b'\\' => escape(scan)?,
            byte => Piece::Byte(byte),
        };
        size += piece.len();
        if keep {
            piece.push_to(&mut kept);
        }
    }
    Ok((size, String::from_utf8_lossy(&kept).into_owned()))
}

/// What an escape stands for.
enum Piece {
    Byte(u8),
    Char(char),
}

impl Piece {
    fn len(&self) -> u64 {
        match self {
            Self::Byte(_) => 1,
            Self::Char(ch) => u64::try_from(ch.len_utf8()).unwrap_or(4),
        }
    }

    fn push_to(&self, out: &mut Vec<u8>) {
        match self {
            Self::Byte(byte) => out.push(*byte),
            Self::Char(ch) => out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
}

/// After a backslash.
fn escape(scan: &mut Scan) -> Result<Piece, Failure> {
    let byte = scan.take()?;
    let piece = match byte {
        Some(b'"' | b'\\' | b'/') => Piece::Byte(byte.unwrap_or_default()),
        Some(b'b') => Piece::Byte(8),
        Some(b'f') => Piece::Byte(12),
        Some(b'n') => Piece::Byte(b'\n'),
        Some(b'r') => Piece::Byte(b'\r'),
        Some(b't') => Piece::Byte(b'\t'),
        Some(b'u') => Piece::Char(unicode(scan)?),
        _ => return scan.bad(BAD_ESCAPE),
    };
    Ok(piece)
}

/// `\uXXXX`, a surrogate pair's two of them.
fn unicode(scan: &mut Scan) -> Result<char, Failure> {
    let high = hex4(scan)?;
    if !(0xD800..0xDC00).contains(&high) || scan.peek()? != Some(b'\\') {
        return Ok(char::from_u32(high).unwrap_or(char::REPLACEMENT_CHARACTER));
    }
    scan.bump();
    if scan.take()? != Some(b'u') {
        return scan.bad(BAD_ESCAPE);
    }
    let low = hex4(scan)?;
    let code = 0x10000 + ((high - 0xD800) << 10) + low.wrapping_sub(0xDC00);
    Ok(char::from_u32(code)
        .filter(|_| (0xDC00..0xE000).contains(&low))
        .unwrap_or(char::REPLACEMENT_CHARACTER))
}

fn hex4(scan: &mut Scan) -> Result<u32, Failure> {
    let mut code = 0;
    for _ in 0..4 {
        let digit = scan.take()?.and_then(|byte| char::from(byte).to_digit(16));
        let Some(digit) = digit else {
            return scan.bad(BAD_HEX);
        };
        code = code * 16 + digit;
    }
    Ok(code)
}

/// Blanks, comments and a byte order mark at the start.
fn space(scan: &mut Scan) -> Result<(), Failure> {
    loop {
        match scan.peek()? {
            Some(b' ' | b'\t' | b'\r' | b'\n') => scan.bump(),
            Some(0xEF) if scan.pos == 0 => {
                for _ in 0..3 {
                    scan.take()?;
                }
            }
            Some(b'/') => comment(scan)?,
            _ => return Ok(()),
        }
    }
}

fn comment(scan: &mut Scan) -> Result<(), Failure> {
    scan.bump();
    match scan.take()? {
        Some(b'/') => {
            while !matches!(scan.take()?, Some(b'\n') | None) {}
            Ok(())
        }
        Some(b'*') => {
            let mut star = false;
            loop {
                match scan.take()? {
                    Some(b'/') if star => return Ok(()),
                    Some(byte) => star = byte == b'*',
                    None => return scan.bad(BAD_COMMENT),
                }
            }
        }
        _ => scan.bad(INVALID_VALUE),
    }
}

/// The bytes of a string as the source has it (its quotes and escapes; maybe cut): unescaped, as many
/// as the parse counted.
pub fn unescape(raw: &[u8]) -> Vec<u8> {
    let mut tick = |_: u64| true;
    let mut scan = Scan::new(Box::new(raw), &mut tick);
    let mut out = Vec::new();
    if scan.peek().ok().flatten() == Some(b'"') {
        scan.bump();
    }
    while let Ok(Some(byte)) = scan.take() {
        let piece = match byte {
            b'"' => break,
            b'\\' => match escape(&mut scan) {
                Ok(piece) => piece,
                Err(_) => break,
            },
            byte => Piece::Byte(byte),
        };
        piece.push_to(&mut out);
    }
    out
}

#[cfg(test)]
#[path = "json_tests.rs"]
mod tests;
