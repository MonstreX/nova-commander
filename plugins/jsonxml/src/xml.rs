//! An XML document parsed into the panel's tree as it is read (no values kept but attributes'): the
//! elements are folders named as written (`item[2]` when their folder has more of that name), their
//! attributes files `@name`, their text `#text`, their comments `#comment`; an element with text only (or
//! nothing) is a file whose value is its text. Under the root folder: the document's element, and its
//! comments.

use nc_plugin_sdk::{Msg, msg};
use quick_xml::events::{BytesStart, Event};

use crate::scan::Failure;
use crate::source::Source;
use crate::tree::{Format, Kind, Node, Tree, unique_names};

const UNCLOSED: Msg = msg!(XmlUnclosed, "The document ends inside an element");
const NO_ELEMENT: Msg = msg!(XmlNoElement, "The document has no element");
pub const TEXT: &str = "#text";
pub const COMMENT: &str = "#comment";

/// How often the parse tells how far it got.
const TICK: u64 = 1 << 20;

/// Text being read: its place, the bytes it writes out, whether it is only blanks.
struct Run {
    start: u64,
    end: u64,
    size: u64,
    blank: bool,
}

struct Builder {
    nodes: Vec<Node>,
    stack: Vec<usize>,
    run: Option<Run>,
}

/// The document of `source` as a tree; `tick` told how many bytes are read, false stopping it.
pub fn parse(source: Source, tick: &mut dyn FnMut(u64) -> bool) -> Result<Tree, Failure> {
    let mut reader = quick_xml::Reader::from_reader(source.reader()?);
    reader.config_mut().trim_text(false);
    let mut build = Builder {
        nodes: vec![Node::new(String::new(), Kind::Element, 0)],
        stack: vec![0],
        run: None,
    };
    let mut buffer = Vec::new();
    let mut next_tick = TICK;
    loop {
        let start = reader.buffer_position();
        if start >= next_tick {
            if !tick(start) {
                return Err(Failure::Stopped);
            }
            next_tick = start + TICK;
        }
        buffer.clear();
        let event = reader.read_event_into(&mut buffer).map_err(|error| {
            let offset = reader.error_position();
            Failure::Syntax {
                offset,
                text: error.to_string(),
            }
        })?;
        let span = (start, reader.buffer_position());
        if matches!(event, Event::Eof) {
            break;
        }
        build.event(&event, span);
    }
    build.finish(reader.buffer_position())?;
    drop(reader);
    Ok(Tree {
        format: Format::Xml,
        source,
        nodes: build.nodes,
    })
}

impl Builder {
    fn event(&mut self, event: &Event, (start, end): (u64, u64)) {
        match event {
            Event::Start(element) => {
                self.flush();
                let node = self.element(element, start);
                self.stack.push(node);
            }
            Event::Empty(element) => {
                self.flush();
                let node = self.element(element, start);
                self.close(node, end);
            }
            Event::End(_) => {
                self.flush();
                if self.stack.len() > 1
                    && let Some(node) = self.stack.pop()
                {
                    self.close(node, end);
                }
            }
            Event::Text(text) => {
                let blank = text.trim().is_empty();
                self.text((start, end), byte_len(&text_of(text.as_bytes())), blank);
            }
            Event::GeneralRef(reference) => {
                let raw = format!("&{};", &**reference);
                self.text((start, end), byte_len(&text_of(raw.as_bytes())), false);
            }
            Event::CData(data) => self.text((start, end), byte_len(data.as_bytes()), false),
            Event::Comment(_) => {
                self.flush();
                let mut node = Node::new(COMMENT.to_string(), Kind::Comment, start + 4);
                node.end = end.saturating_sub(3).max(node.start);
                node.size = node.end - node.start;
                self.add(node);
            }
            _ => self.flush(),
        }
    }

    /// The element of `start` opened at `at`, its attributes its first files: its index.
    fn element(&mut self, start: &BytesStart, at: u64) -> usize {
        let name = start.name().as_ref().to_string();
        let node = self.add(Node::new(name, Kind::Element, at));
        for attribute in start.attributes().flatten() {
            let name = format!("@{}", attribute.key.as_ref());
            let value = (attribute.normalized_value(quick_xml::XmlVersion::Implicit1_0))
                .map_or_else(|_| attribute.value.to_string(), |value| value.into_owned());
            let mut file = Node::new(name, Kind::Attribute, at);
            file.size = byte_len(value.as_bytes());
            file.value = Some(value.into_boxed_str());
            let index = self.nodes.len();
            self.nodes.push(file);
            self.nodes[node].children.push(index);
        }
        node
    }

    /// `node` added to the open element.
    fn add(&mut self, node: Node) -> usize {
        let index = self.nodes.len();
        self.nodes.push(node);
        let parent = self.stack.last().copied().unwrap_or(0);
        self.nodes[parent].children.push(index);
        index
    }

    fn text(&mut self, (start, end): (u64, u64), size: u64, blank: bool) {
        let run = self.run.get_or_insert(Run {
            start,
            end,
            size: 0,
            blank: true,
        });
        run.end = end;
        run.size += size;
        run.blank &= blank;
    }

    /// The text read so far, a file unless it is blanks only.
    fn flush(&mut self) {
        let Some(run) = self.run.take().filter(|run| !run.blank) else {
            return;
        };
        let mut node = Node::new(TEXT.to_string(), Kind::Text, run.start);
        node.end = run.end;
        node.size = run.size;
        self.add(node);
    }

    /// The element `node` ends at `end`: one with text only, or nothing, a file of that text.
    fn close(&mut self, node: usize, end: u64) {
        let children = std::mem::take(&mut self.nodes[node].children);
        let only_text = match children.as_slice() {
            [] => Some((end, end, 0)),
            [text] if self.nodes[*text].kind == Kind::Text => {
                let text = &self.nodes[*text];
                Some((text.start, text.end, text.size))
            }
            _ => None,
        };
        let element = &mut self.nodes[node];
        match only_text {
            Some((start, end, size)) => {
                element.kind = Kind::Leaf;
                (element.start, element.end, element.size) = (start, end, size);
            }
            None => {
                element.end = end;
                element.size = end - element.start;
                self.nodes[node].sorted = unique_names(&mut self.nodes, &children, Format::Xml);
                self.nodes[node].children = children;
            }
        }
    }

    fn finish(&mut self, end: u64) -> Result<(), Failure> {
        self.flush();
        if self.stack.len() > 1 {
            return Err(Failure::Bad {
                offset: end,
                what: UNCLOSED,
            });
        }
        let children = std::mem::take(&mut self.nodes[0].children);
        if !(children.iter())
            .any(|&child| matches!(self.nodes[child].kind, Kind::Element | Kind::Leaf))
        {
            return Err(Failure::Bad {
                offset: end,
                what: NO_ELEMENT,
            });
        }
        let sorted = unique_names(&mut self.nodes, &children, Format::Xml);
        let root = &mut self.nodes[0];
        root.sorted = sorted;
        root.children = children;
        root.end = end;
        root.size = end;
        Ok(())
    }
}

fn byte_len(text: &[u8]) -> u64 {
    u64::try_from(text.len()).unwrap_or(u64::MAX)
}

/// The text of a node as the source has it (maybe cut): its references and `CDATA` sections read; as
/// many bytes as the parse counted.
pub fn text_of(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.iter().position(|&byte| matches!(byte, b'&' | b'<')) {
        out.extend_from_slice(&rest[..at]);
        rest = &rest[at..];
        if let Some(data) = rest.strip_prefix(b"<![CDATA[") {
            let end = find(data, b"]]>").unwrap_or(data.len());
            out.extend_from_slice(&data[..end]);
            rest = data.get(end + 3..).unwrap_or_default();
            continue;
        }
        let (text, taken) = reference(rest).unwrap_or_else(|| (rest[..1].to_vec(), 1));
        out.extend_from_slice(&text);
        rest = &rest[taken..];
    }
    out.extend_from_slice(rest);
    out
}

/// A reference at the start of `raw` (`&amp;`, `&#10;`): its text and its length.
fn reference(raw: &[u8]) -> Option<(Vec<u8>, usize)> {
    let end = raw.iter().take(12).position(|&byte| byte == b';')?;
    let name = std::str::from_utf8(raw.get(..=end)?).ok()?;
    let text = quick_xml::escape::unescape(name).ok()?;
    Some((text.as_bytes().to_vec(), end + 1))
}

fn find(data: &[u8], what: &[u8]) -> Option<usize> {
    data.windows(what.len()).position(|window| window == what)
}

#[cfg(test)]
#[path = "xml_tests.rs"]
mod tests;
