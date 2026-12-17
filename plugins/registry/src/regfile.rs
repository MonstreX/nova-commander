//! Changes of the registry as a `.reg` file tells them: the keys with their values, a key or a value
//! deleted. Written as the registry editor of today writes it (UTF-16, "Version 5.00"); read in that form
//! and in the old `REGEDIT4`. Every change of the plugin's is such a list: done by the plugin itself, or
//! as a file by the system's `reg.exe` as administrator.

use nc_plugin_sdk::msg;
use nc_plugin_sdk::system::from_code_page;
use nc_plugin_sdk::system::registry::{Root, kinds};

use crate::data::{self, Shape};
use crate::names::Place;

const HEADER: &str = "Windows Registry Editor Version 5.00";
const OLD_HEADER: &str = "REGEDIT4";
/// The bytes of a binary value on one line.
const BYTES_A_LINE: usize = 24;

/// A value's type and bytes.
pub type Content = (u32, Vec<u8>);

/// A key of the file: made (or deleted whole), its values set (or, with no content, deleted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub place: Place,
    pub delete: bool,
    pub values: Vec<(String, Option<Content>)>,
}

impl Section {
    /// The key made, or there already.
    pub fn key(place: Place) -> Self {
        Self {
            place,
            delete: false,
            values: Vec::new(),
        }
    }

    /// The key deleted with all under it.
    pub fn deleted(place: Place) -> Self {
        Self {
            delete: true,
            ..Self::key(place)
        }
    }

    /// The key's value set, or with no content deleted.
    #[must_use]
    pub fn value(mut self, name: &str, content: Option<Content>) -> Self {
        self.values.push((name.to_string(), content));
        self
    }
}

/// A line of the file that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bad {
    pub line: usize,
    pub text: String,
}

/// The file's bytes. A name with a line end (or another control character) in it cannot be written: the
/// rest of it would be read as lines of their own. The error is that name.
pub fn write(sections: &[Section]) -> Result<Vec<u8>, String> {
    let mut out = format!("{HEADER}\r\n\r\n");
    for section in sections {
        let place = clean(&section.place.text())?;
        let minus = if section.delete { "-" } else { "" };
        out.push_str(&format!("[{minus}{place}]\r\n"));
        for (name, content) in &section.values {
            out.push_str(&value_line(&clean(name)?, content.as_ref()));
        }
        out.push_str("\r\n");
    }
    let mut bytes = b"\xFF\xFE".to_vec();
    bytes.extend(data::utf16(&out));
    Ok(bytes)
}

fn clean(name: &str) -> Result<String, String> {
    match name.contains(char::is_control) {
        true => Err(name.chars().filter(|ch| !ch.is_control()).collect()),
        false => Ok(name.to_string()),
    }
}

fn value_line(name: &str, content: Option<&Content>) -> String {
    let name = match name {
        "" => "@".to_string(),
        name => quoted(name),
    };
    let content = content.map_or_else(|| "-".to_string(), |(kind, data)| content_text(*kind, data));
    format!("{name}={content}\r\n")
}

fn quoted(text: &str) -> String {
    let text = text.replace('\\', r"\\").replace('"', "\\\"");
    format!("\"{text}\"")
}

fn content_text(kind: u32, data: &[u8]) -> String {
    if kind == kinds::SZ {
        // Only what reads back to the very same bytes is written as a string.
        let text = data::to_line(kind, data).filter(|text| data::text_bytes(text) == data);
        if let Some(text) = text {
            return quoted(&text);
        }
    }
    if kind == kinds::DWORD && data::shape(kind, data) == Shape::Number {
        return format!("dword:{:08x}", data::number(kind, data).unwrap_or(0));
    }
    let prefix = match kind {
        kinds::BINARY => "hex:".to_string(),
        kind => format!("hex({kind:x}):"),
    };
    let lines: Vec<String> = (data.chunks(BYTES_A_LINE))
        .map(|line| {
            let digits: Vec<String> = line.iter().map(|byte| format!("{byte:02x}")).collect();
            digits.join(",")
        })
        .collect();
    format!("{prefix}{}", lines.join(",\\\r\n  "))
}

/// Whether a file's bytes start as a `.reg` file does.
pub fn is_reg(bytes: &[u8]) -> bool {
    // The start alone: an even number of bytes, as UTF-16 has.
    let start = &bytes[..bytes.len().min(512)];
    let text = decoded(start);
    header(text.trim_start().lines().next().unwrap_or("")).is_some()
}

/// Whether the header is the old one's; none for no header.
fn header(line: &str) -> Option<bool> {
    let line = line.trim();
    let is = |header: &str| line.eq_ignore_ascii_case(header);
    if is(OLD_HEADER) {
        return Some(true);
    }
    is(HEADER).then_some(false)
}

/// The file's text: UTF-16 or UTF-8 by its mark, else UTF-8, or for bytes that are none the system's ANSI
/// code page, the old form's.
fn decoded(bytes: &[u8]) -> String {
    if let Some(wide) = bytes.strip_prefix(b"\xFF\xFE") {
        let (pairs, _) = wide.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        return String::from_utf16_lossy(&units);
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    ansi(bytes)
}

fn ansi(bytes: &[u8]) -> String {
    std::str::from_utf8(bytes).map_or_else(|_| from_code_page(bytes, false), str::to_string)
}

/// The file's changes in their order.
pub fn parse(bytes: &[u8]) -> Result<Vec<Section>, Bad> {
    let text = decoded(bytes);
    let mut lines = logical_lines(&text).into_iter();
    let no_header = || {
        let text = msg!(
            NotReg,
            "It is no .reg file: its first line is not the one of one"
        );
        bad(1, text.text())
    };
    let (_, first) = lines.next().ok_or_else(no_header)?;
    let old = header(&first).ok_or_else(no_header)?;
    let mut sections: Vec<Section> = Vec::new();
    for (line, text) in lines {
        if text.starts_with('[') {
            let section = section_of(&text);
            let unknown = || bad(line, msg!(BadKey, "No key of the registry's").text());
            sections.push(section.ok_or_else(unknown)?);
            continue;
        }
        let value = value_of(&text, old);
        let unread = || bad(line, msg!(BadValue, "The value cannot be read").text());
        let value = value.ok_or_else(unread)?;
        let section = sections.last_mut().ok_or_else(unread)?;
        // Values under a key deleted are the registry editor's nothing.
        if !section.delete {
            section.values.push(value);
        }
    }
    Ok(sections)
}

fn bad(line: usize, text: &str) -> Bad {
    Bad {
        line,
        text: text.to_string(),
    }
}

/// The lines that say something with their numbers from 1: a line ending with `\` goes on in the next,
/// comments and empty lines left out. A string goes on over a line end inside its quotes, as the registry
/// editor writes one.
fn logical_lines(text: &str) -> Vec<(usize, String)> {
    let mut lines = Vec::new();
    let mut open: Option<(usize, String)> = None;
    for (index, line) in text.lines().enumerate() {
        let (start, whole) = match open.take() {
            Some((start, mut whole)) if in_string(&whole) => {
                whole.push_str("\r\n");
                whole.push_str(line);
                (start, whole)
            }
            Some((start, whole)) => (start, format!("{whole}{}", line.trim())),
            None => (index + 1, line.trim().to_string()),
        };
        if whole.is_empty() || whole.starts_with(';') {
            continue;
        }
        if in_string(&whole) {
            open = Some((start, whole));
        } else if let Some(before) = whole.strip_suffix('\\') {
            open = Some((start, before.to_string()));
        } else {
            lines.push((start, whole.trim_end().to_string()));
        }
    }
    lines.extend(open);
    lines
}

/// Whether a value's line ends inside its quotes.
fn in_string(line: &str) -> bool {
    if !line.starts_with(['"', '@']) {
        return false;
    }
    let mut inside = false;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' if inside => {
                chars.next();
            }
            '"' => inside = !inside,
            _ => {}
        }
    }
    inside
}

fn section_of(line: &str) -> Option<Section> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    let (inner, delete) = match inner.strip_prefix('-') {
        Some(inner) => (inner, true),
        None => (inner, false),
    };
    // To the letter, as the registry editor reads it: what is typed may be pasted or sloppy, here
    // `[-HKCU\x\ ]` is the key named by a blank, never `x` itself.
    let (root, key) = inner.split_once('\\').unwrap_or((inner, ""));
    let root = Root::parse(root)?;
    if inner.contains('\\') && key.split('\\').any(str::is_empty) {
        return None;
    }
    let place = Place::new(root, key);
    Some(match delete {
        true => Section::deleted(place),
        false => Section::key(place),
    })
}

fn value_of(line: &str, old: bool) -> Option<(String, Option<Content>)> {
    let (name, rest) = match line.strip_prefix('@') {
        Some(rest) => (String::new(), rest),
        None => unquoted(line)?,
    };
    let content = rest.trim_start().strip_prefix('=')?.trim();
    if content == "-" {
        return Some((name, None));
    }
    Some((name, Some(content_of(content, old)?)))
}

fn content_of(text: &str, old: bool) -> Option<Content> {
    if text.starts_with('"') {
        let (string, rest) = unquoted(text)?;
        return rest
            .trim()
            .is_empty()
            .then(|| (kinds::SZ, data::text_bytes(&string)));
    }
    let (kind, digits) = text.split_once(':')?;
    let kind = kind.trim().to_ascii_lowercase();
    if kind == "dword" {
        let number = u32::from_str_radix(digits.trim(), 16).ok()?;
        return Some((kinds::DWORD, number.to_le_bytes().to_vec()));
    }
    let number = kind.strip_prefix("hex")?;
    let kind = match number {
        "" => kinds::BINARY,
        number => {
            let number = number.strip_prefix('(')?.strip_suffix(')')?;
            u32::from_str_radix(number, 16).ok()?
        }
    };
    let bytes = data::parse_hex(digits)?;
    let string = matches!(data::shape_of(kind), Shape::Text | Shape::Lines);
    // The old form holds a string's bytes as one for each letter.
    let bytes = match old && string {
        true => data::utf16(&ansi(&bytes)),
        false => bytes,
    };
    Some((kind, bytes))
}

/// The string a line starts with, its escapes undone, and the rest after it.
fn unquoted(line: &str) -> Option<(String, &str)> {
    let mut text = String::new();
    let inner = line.strip_prefix('"')?;
    let mut chars = inner.char_indices();
    while let Some((at, ch)) = chars.next() {
        match ch {
            '"' => return Some((text, &inner[at + 1..])),
            '\\' => text.push(chars.next()?.1),
            ch => text.push(ch),
        }
    }
    None
}

#[cfg(test)]
#[path = "regfile_tests.rs"]
mod tests;
