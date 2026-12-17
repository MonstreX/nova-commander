//! Which files the plugin takes, how a command names a document, and a parse's failure told: JSON and
//! XML told apart by their first character (`{` `[` or a comment: JSON; `<`: XML).

use std::path::{Path, PathBuf};

use nc_plugin_sdk::msg;

use crate::scan::Failure;
use crate::source::Source;
use crate::tree::{Format, Tree};
use crate::{json, xml};

/// The names Enter opens (Ctrl+PgDn any file that looks like JSON or XML).
pub const ENTER_EXTENSIONS: [&str; 12] = [
    "json",
    "jsonc",
    "geojson",
    "har",
    "webmanifest",
    "xml",
    "xsd",
    "xsl",
    "xslt",
    "wsdl",
    "resx",
    "xaml",
];

/// How much of a file its kind is told from.
const HEAD: usize = 4096;

/// Whether Enter opens the file `path`.
pub fn enter_takes(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ENTER_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        })
}

/// The format `head` (a document's first bytes) starts as.
pub fn sniff(head: &[u8]) -> Option<Format> {
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    let first = head.iter().find(|byte| !byte.is_ascii_whitespace())?;
    match first {
        b'{' | b'[' | b'/' => Some(Format::Json),
        b'<' => Some(Format::Xml),
        _ => None,
    }
}

/// The format of the file `path` by its first bytes.
pub fn sniff_file(path: &Path) -> Option<Format> {
    use std::io::Read as _;
    let mut head = Vec::with_capacity(HEAD);
    let file = std::fs::File::open(path).ok()?;
    file.take(HEAD as u64).read_to_end(&mut head).ok()?;
    sniff(&head)
}

/// The document of `source` parsed as `format`.
pub fn parse(
    source: Source,
    format: Format,
    tick: &mut dyn FnMut(u64) -> bool,
) -> Result<Tree, Failure> {
    match format {
        Format::Json => json::parse(source, tick),
        Format::Xml => xml::parse(source, tick),
    }
}

/// A failure's lines in a message; none for one the user made (stopped) or none at all (a JSON document
/// of one value, not the plugin's).
pub fn failure_lines(failure: &Failure) -> Option<Vec<String>> {
    let offset = |offset: &u64| msg!(FileOffset, "File offset: {}").fill(&[offset]);
    match failure {
        Failure::Bad { offset: at, what } => Some(vec![what.text().to_string(), offset(at)]),
        Failure::Syntax { offset: at, text } => Some(vec![text.clone(), offset(at)]),
        Failure::Io(error) => Some(vec![error.to_string()]),
        Failure::Stopped | Failure::NoFolder => None,
    }
}

/// What a command after `json:` / `xml:` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
    Clipboard { pointer: String },
    File { path: PathBuf, pointer: String },
}

/// `command` (`file`, `file:pointer`, `clipboard:`, `clipboard:pointer`; a name in quotes) read, a
/// name without a folder in `folder`: the file is the longest part before a colon that is one.
pub fn named(command: &str, folder: Option<&Path>) -> Option<Named> {
    let command = command.trim();
    if command.is_empty() {
        return None;
    }
    if let Some(pointer) = strip_clipboard(command) {
        return Some(Named::Clipboard {
            pointer: pointer.to_string(),
        });
    }
    let full = |name: &str| {
        let path = PathBuf::from(name.trim().trim_matches('"'));
        match folder {
            Some(folder) if path.is_relative() => folder.join(path),
            _ => path,
        }
    };
    let whole = full(command);
    if whole.is_file() {
        return Some(Named::File {
            path: whole,
            pointer: String::new(),
        });
    }
    let colons = command.match_indices(':').map(|(at, _)| at).rev();
    for at in colons {
        let path = full(&command[..at]);
        if path.is_file() {
            return Some(Named::File {
                path,
                pointer: command[at + 1..].to_string(),
            });
        }
    }
    Some(Named::File {
        path: whole,
        pointer: String::new(),
    })
}

fn strip_clipboard(command: &str) -> Option<&str> {
    let word = "clipboard";
    let head = command.get(..word.len())?;
    if !head.eq_ignore_ascii_case(word) {
        return None;
    }
    let rest = &command[word.len()..];
    match rest.strip_prefix(':') {
        Some(pointer) => Some(pointer),
        None if rest.is_empty() => Some(""),
        None => None,
    }
}

#[cfg(test)]
#[path = "opening_tests.rs"]
mod tests;
