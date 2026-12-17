//! A value's bytes as the user reads and writes them: as a file (strings as UTF-8 text, a multi-string a
//! line for each, numbers in decimal, the rest byte for byte), as one line in the dialogs and as the
//! panel's description.

use nc_plugin_sdk::msg;
use nc_plugin_sdk::system::registry::kinds;

/// The types by their system names, those chosen from first.
pub const KINDS: [(u32, &str); 12] = [
    (kinds::SZ, "REG_SZ"),
    (kinds::EXPAND_SZ, "REG_EXPAND_SZ"),
    (kinds::MULTI_SZ, "REG_MULTI_SZ"),
    (kinds::DWORD, "REG_DWORD"),
    (kinds::QWORD, "REG_QWORD"),
    (kinds::BINARY, "REG_BINARY"),
    (kinds::NONE, "REG_NONE"),
    (kinds::DWORD_BIG_ENDIAN, "REG_DWORD_BIG_ENDIAN"),
    (kinds::LINK, "REG_LINK"),
    (kinds::RESOURCE_LIST, "REG_RESOURCE_LIST"),
    (
        kinds::FULL_RESOURCE_DESCRIPTOR,
        "REG_FULL_RESOURCE_DESCRIPTOR",
    ),
    (
        kinds::RESOURCE_REQUIREMENTS_LIST,
        "REG_RESOURCE_REQUIREMENTS_LIST",
    ),
];

/// The longest description: what a panel's column can show of a value.
const SHOWN: usize = 256;
/// The bytes a binary value's description shows.
const SHOWN_BYTES: usize = 64;

pub fn type_name(kind: u32) -> String {
    (KINDS.iter().find(|(known, _)| *known == kind))
        .map_or_else(|| format!("0x{kind:X}"), |(_, name)| (*name).to_string())
}

/// How a value is read and written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Text,
    Lines,
    Number,
    Bytes,
}

/// The shape of the type `kind`'s values.
pub fn shape_of(kind: u32) -> Shape {
    match kind {
        kinds::SZ | kinds::EXPAND_SZ | kinds::LINK => Shape::Text,
        kinds::MULTI_SZ => Shape::Lines,
        kinds::DWORD | kinds::DWORD_BIG_ENDIAN | kinds::QWORD => Shape::Number,
        _ => Shape::Bytes,
    }
}

/// The shape of a value: its type's when its bytes are whole for it - half a character, a string with
/// more after its end, a number of another length would be lost as text.
pub fn shape(kind: u32, data: &[u8]) -> Shape {
    let whole = match shape_of(kind) {
        Shape::Text => read_text(data).is_some_and(|text| !text.contains('\0')),
        Shape::Lines => {
            read_text(data).is_some_and(|text| !text.contains("\0\0") && !text.starts_with('\0'))
        }
        Shape::Number => data.len() == number_length(kind),
        Shape::Bytes => true,
    };
    if whole { shape_of(kind) } else { Shape::Bytes }
}

fn number_length(kind: u32) -> usize {
    if kind == kinds::QWORD { 8 } else { 4 }
}

/// UTF-16's characters without the NULs at the end; none for bytes that are no exact text.
fn read_text(data: &[u8]) -> Option<String> {
    let (pairs, rest) = data.as_chunks::<2>();
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    let text = String::from_utf16(&units).ok()?;
    rest.is_empty()
        .then(|| text.trim_end_matches('\0').to_string())
}

pub fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// A string's bytes, its NUL at the end.
pub fn text_bytes(text: &str) -> Vec<u8> {
    utf16(&format!("{text}\0"))
}

/// The strings of a multi-string as its bytes: each with its NUL, one more at the end.
fn lines_bytes<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let text: String = lines
        .filter(|line| !line.is_empty())
        .map(|line| format!("{line}\0"))
        .collect();
    utf16(&format!("{text}\0"))
}

/// A number's value; none for another shape.
pub fn number(kind: u32, data: &[u8]) -> Option<u64> {
    match kind {
        kinds::DWORD => Some(u64::from(u32::from_le_bytes(data.try_into().ok()?))),
        kinds::DWORD_BIG_ENDIAN => Some(u64::from(u32::from_be_bytes(data.try_into().ok()?))),
        kinds::QWORD => Some(u64::from_le_bytes(data.try_into().ok()?)),
        _ => None,
    }
}

/// A number's bytes in the type `kind`; none when it is too big for it.
fn number_bytes(kind: u32, number: u64) -> Option<Vec<u8>> {
    if kind == kinds::QWORD {
        return Some(number.to_le_bytes().to_vec());
    }
    let number = u32::try_from(number).ok()?;
    Some(match kind {
        kinds::DWORD_BIG_ENDIAN => number.to_be_bytes().to_vec(),
        _ => number.to_le_bytes().to_vec(),
    })
}

/// A number as typed: decimal, or hexadecimal after `0x`.
pub fn parse_number(text: &str) -> Option<u64> {
    let text = text.trim();
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
    let (digits, radix) = hex.map_or((text, 10), |hex| (hex, 16));
    // `from_str_radix` alone would take a sign.
    (!digits.starts_with('+'))
        .then(|| u64::from_str_radix(digits, radix).ok())
        .flatten()
}

/// Bytes as two hexadecimal digits each, a blank between.
pub fn hex(data: &[u8]) -> String {
    let digits: Vec<String> = data.iter().map(|byte| format!("{byte:02X}")).collect();
    digits.join(" ")
}

/// Bytes typed in hexadecimal: pairs of digits, with or without blanks and commas between; none for
/// anything else.
pub fn parse_hex(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for part in text.split(|ch: char| ch.is_whitespace() || ch == ',') {
        let digits = part.as_bytes();
        // A digit alone is a byte of its own ("1 2"), an odd run of them is a slip.
        if digits.len() > 1 && !digits.len().is_multiple_of(2) {
            return None;
        }
        for pair in digits.chunks(2) {
            let pair = std::str::from_utf8(pair).ok()?;
            if !pair.chars().all(|ch| ch.is_ascii_hexdigit()) {
                return None;
            }
            bytes.push(u8::from_str_radix(pair, 16).ok()?);
        }
    }
    Some(bytes)
}

/// The value as a file's bytes.
pub fn to_file(kind: u32, data: &[u8]) -> Vec<u8> {
    match shape(kind, data) {
        Shape::Text => read_text(data).unwrap_or_default().into_bytes(),
        Shape::Lines => read_text(data)
            .unwrap_or_default()
            .replace('\0', "\r\n")
            .into_bytes(),
        Shape::Number => number(kind, data).unwrap_or(0).to_string().into_bytes(),
        Shape::Bytes => data.to_vec(),
    }
}

/// A text file's characters: UTF-8, or UTF-16 by its mark; none for bytes that are no text.
fn file_text(bytes: &[u8]) -> Option<String> {
    if let Some(wide) = bytes.strip_prefix(b"\xFF\xFE") {
        return read_text(wide);
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    std::str::from_utf8(bytes).ok().map(str::to_string)
}

/// A file's bytes as a value of the type `kind` and the shape `shape` (a value edited keeps the shape
/// it was written out in); the error tells what is wrong.
pub fn from_file(kind: u32, shape: Shape, bytes: &[u8]) -> Result<Vec<u8>, String> {
    if shape == Shape::Bytes {
        return Ok(bytes.to_vec());
    }
    let text =
        file_text(bytes).ok_or_else(|| msg!(NotText, "The file is no UTF-8 text").to_string())?;
    match shape {
        Shape::Lines => Ok(lines_bytes(text.lines())),
        Shape::Number => parsed_number(kind, &text),
        _ => Ok(text_bytes(&text)),
    }
}

fn parsed_number(kind: u32, text: &str) -> Result<Vec<u8>, String> {
    parse_number(text)
        .and_then(|number| number_bytes(kind, number))
        .ok_or_else(|| {
            let text = text.trim();
            msg!(NotNumber, "\"{0}\" is no number of the type {1}").fill(&[&text, &type_name(kind)])
        })
}

/// The type a new value of these bytes gets: a text's a string, any other's binary (FAR's Registry
/// Browser's rule for files copied in).
pub fn guess_kind(bytes: &[u8]) -> u32 {
    let control = |ch: char| ch.is_control() && !matches!(ch, '\r' | '\n' | '\t');
    match file_text(bytes) {
        Some(text) if !text.is_empty() && !text.contains(control) => kinds::SZ,
        _ => kinds::BINARY,
    }
}

/// The value as one line to edit; none for one that is several (the editor's work).
pub fn to_line(kind: u32, data: &[u8]) -> Option<String> {
    match shape(kind, data) {
        Shape::Text => read_text(data).filter(|text| !text.contains(char::is_control)),
        Shape::Lines => None,
        Shape::Number => number(kind, data).map(|number| number.to_string()),
        Shape::Bytes => Some(hex(data)),
    }
}

/// A line typed as a value of the type `kind`, in the shape `shape`.
pub fn from_line(kind: u32, shape: Shape, line: &str) -> Result<Vec<u8>, String> {
    match shape {
        Shape::Text => Ok(text_bytes(line)),
        Shape::Lines => Ok(lines_bytes(std::iter::once(line))),
        Shape::Number => parsed_number(kind, line),
        Shape::Bytes => parse_hex(line).ok_or_else(|| {
            msg!(
                NotHex,
                "Bytes are written as pairs of hexadecimal digits: 01 AB FF"
            )
            .to_string()
        }),
    }
}

/// The value's bytes for another type: a text, the strings of a multi-string and a number say the same in
/// the new one when they can ("10" as a number, 7 as a text), any other value keeps its bytes.
pub fn converted(kind: u32, data: &[u8], new: u32) -> Vec<u8> {
    let (from, to) = (shape(kind, data), shape_of(new));
    if from == Shape::Bytes || to == Shape::Bytes || kind == new {
        return data.to_vec();
    }
    from_file(new, to, &to_file(kind, data)).unwrap_or_else(|_| data.to_vec())
}

/// The value in the panel's column: one line, cut where no column shows more.
pub fn describe(kind: u32, data: &[u8]) -> String {
    let text = match shape(kind, data) {
        Shape::Text => read_text(data).unwrap_or_default(),
        Shape::Lines => {
            let text = read_text(data).unwrap_or_default();
            let lines: Vec<String> = (text.split('\0').filter(|line| !line.is_empty()))
                .map(|line| format!("\"{line}\""))
                .collect();
            lines.join(" ")
        }
        Shape::Number => {
            let number = number(kind, data).unwrap_or(0);
            let width = number_length(kind) * 2;
            format!("0x{number:0width$X} ({number})")
        }
        Shape::Bytes if data.len() > SHOWN_BYTES => format!("{} …", hex(&data[..SHOWN_BYTES])),
        Shape::Bytes => hex(data),
    };
    (text.chars().take(SHOWN))
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}

#[cfg(test)]
#[path = "data_tests.rs"]
mod tests;
