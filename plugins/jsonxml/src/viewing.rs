//! What the viewer is given: a folder of the document whole (F3 on ".."), the entries selected together
//! (Alt+Shift+F3), written to files of the plugin's own the viewer deletes as it closes.

use std::io::Write;
use std::path::PathBuf;

use nc_plugin_sdk::system::{create_new_private, temp_folder};
use nc_plugin_sdk::{Error, ErrorKind};

use crate::document::Document;
use crate::tree::{Format, Kind};

/// How many characters of a name a file's name keeps: a key may be as long as the document.
const MOST_NAME: usize = 100;

/// The plugin's folder for the viewer's files, made new (a name nobody foresees, only the user's) when
/// one is needed, removed with the plugin.
pub struct Spool {
    folder: Option<PathBuf>,
    count: u64,
}

impl Spool {
    pub fn new() -> Self {
        Self {
            folder: None,
            count: 0,
        }
    }

    /// `data` in a new file named after `name`.
    pub fn write(&mut self, name: &str, data: &[u8]) -> Result<PathBuf, Error> {
        let folder = match &self.folder {
            Some(folder) => folder.clone(),
            None => temp_folder("nc-jsonxml").map_err(other)?,
        };
        self.folder = Some(folder.clone());
        self.count += 1;
        let path = folder.join(format!("{}-{}", self.count, file_name(name)));
        let mut file = create_new_private(&path).map_err(other)?;
        file.write_all(data).map_err(other)?;
        Ok(path)
    }
}

impl Default for Spool {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Spool {
    fn drop(&mut self) {
        if let Some(folder) = &self.folder {
            let _ = nc_plugin_sdk::system::remove_folder(folder);
        }
    }
}

/// `name` as a file's name: the characters no system takes as `_`, a long one cut before its extension.
pub fn file_name(name: &str) -> String {
    let name = match name.chars().count() > MOST_NAME {
        false => name.to_string(),
        true => {
            let extension = (name.rfind('.'))
                .map(|dot| &name[dot..])
                .filter(|extension| extension.chars().count() <= 10)
                .unwrap_or("");
            let kept = MOST_NAME - extension.chars().count();
            format!("{}{extension}", name.chars().take(kept).collect::<String>())
        }
    };
    let name: String = (name.chars())
        .map(|ch| match ch {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            ch if ch.is_control() => '_',
            ch => ch,
        })
        .collect();
    match name.trim_matches([' ', '.']) {
        "" => "document".to_string(),
        _ => name,
    }
}

/// The entries `names` of the folder `path` as one text: for JSON an object of them as the source has
/// them, for XML each after a comment with its path.
pub fn group(document: &Document, path: &str, names: &[String]) -> Result<Vec<u8>, Error> {
    let tree = &document.tree;
    let mut out = Vec::new();
    let json = tree.format == Format::Json;
    if json {
        out.extend_from_slice(b"{\n");
    }
    for (index, name) in names.iter().enumerate() {
        let full = tree.path_in(path, Some(name));
        let node = document.node(&full)?;
        let data = match tree.nodes[node].kind {
            Kind::Str => raw(document, node)?,
            _ => document.bytes(node)?,
        };
        if json {
            let comma = if index + 1 < names.len() { "," } else { "" };
            let key = tree.nodes[node].key();
            out.extend_from_slice(format!("  {}: ", quoted(key)).as_bytes());
            out.extend_from_slice(&data);
            out.extend_from_slice(format!("{comma}\n").as_bytes());
        } else {
            let pointer = document.pointer(&full);
            out.extend_from_slice(format!("<!-- {pointer} -->\n").as_bytes());
            out.extend_from_slice(&data);
            out.extend_from_slice(b"\n");
        }
    }
    if json {
        out.extend_from_slice(b"}\n");
    }
    Ok(out)
}

/// A JSON string as the source has it, with its quotes.
fn raw(document: &Document, node: usize) -> Result<Vec<u8>, Error> {
    let node = &document.tree.nodes[node];
    let mut opened = document.tree.source.open().map_err(other)?;
    opened
        .bytes(node.start, node.end - node.start)
        .map_err(other)
}

/// `text` as a JSON string.
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            ch if u32::from(ch) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(ch))),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn other(error: std::io::Error) -> Error {
    Error::new(ErrorKind::Other, error.to_string())
}

#[cfg(test)]
#[path = "viewing_tests.rs"]
mod tests;
