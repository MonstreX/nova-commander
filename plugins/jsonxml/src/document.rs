//! A document opened on a panel: its folders listed, its files read for the viewer and for copies, the
//! paths the panel's keys hand out (JSON pointers, XPath for XML).

use std::path::PathBuf;

use nc_plugin_sdk::{Error, ErrorKind, FileEntry, msg};

use crate::source::Source;
use crate::tree::{Format, Kind, Tree};
use crate::value::{self, Output};
use crate::xml;

pub struct Document {
    pub tree: Tree,
    /// The file's name, or the clipboard's.
    pub title: String,
    /// Objects, arrays and elements shown as files (JSON Browser's Shift+F7).
    pub as_files: bool,
    /// The output of the file read last, kept for its next piece.
    made: Option<(usize, Output)>,
}

impl Document {
    pub fn new(tree: Tree, title: String) -> Self {
        Self {
            tree,
            title,
            as_files: false,
            made: None,
        }
    }

    /// The file the document is, if it is one.
    pub fn file(&self) -> Option<&PathBuf> {
        match &self.tree.source {
            Source::File(path) => Some(path),
            Source::Memory(_) => None,
        }
    }

    pub fn prefix(&self) -> &'static str {
        match self.tree.format {
            Format::Json => "json",
            Format::Xml => "xml",
        }
    }

    /// The node at `path`.
    pub fn node(&self, path: &str) -> Result<usize, Error> {
        self.tree.find(path).ok_or_else(|| not_there(path))
    }

    /// The entries of the folder `path`.
    pub fn list(&self, path: &str) -> Result<Vec<FileEntry>, Error> {
        let folder = self.node(path)?;
        if !self.is_folder(folder) && folder != 0 {
            return Err(not_there(path));
        }
        let mut opened = self.tree.source.open().map_err(other)?;
        let entries = (self.tree.nodes[folder].children.iter())
            .map(|&child| self.entry(&mut opened, child))
            .collect();
        Ok(entries)
    }

    /// The entry `path`, its value read when it is a file.
    pub fn stat(&self, path: &str) -> Result<FileEntry, Error> {
        let node = self.node(path)?;
        if node == 0 {
            return Ok(FileEntry::folder(""));
        }
        let mut opened = self.tree.source.open().map_err(other)?;
        Ok(self.entry(&mut opened, node))
    }

    fn is_folder(&self, node: usize) -> bool {
        self.tree.nodes[node].kind.is_container() && !self.as_files
    }

    fn entry(&self, opened: &mut crate::source::Opened, index: usize) -> FileEntry {
        let node = &self.tree.nodes[index];
        let mut entry = if self.is_folder(index) {
            FileEntry::folder(node.name.clone())
        } else {
            FileEntry::file(node.name.clone(), node.size)
        };
        entry.size = node.size;
        entry.description = match node.kind {
            Kind::Object => format!("{{{}}}", node.children.len()),
            Kind::Array => format!("[{}]", node.children.len()),
            Kind::Element => format!("<{}>", node.children.len()),
            _ => value::preview(opened, node),
        };
        entry
    }

    /// Up to `buffer.len()` bytes of the file `path` from `offset`.
    pub fn read(&mut self, path: &str, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let node = self.node(path)?;
        if self.is_folder(node) || node == 0 {
            return Err(Error::new(ErrorKind::Other, format!("{path} is a folder")));
        }
        let mut opened = self.tree.source.open().map_err(other)?;
        if self.made.as_ref().is_none_or(|(made, _)| *made != node) {
            let output = value::output(&mut opened, &self.tree.nodes[node]).map_err(other)?;
            self.made = Some((node, output));
        }
        let Some((_, output)) = &self.made else {
            return Ok(0);
        };
        value::read(&mut opened, output, offset, buffer).map_err(other)
    }

    /// The whole output of `node`.
    pub fn bytes(&self, node: usize) -> Result<Vec<u8>, Error> {
        let mut opened = self.tree.source.open().map_err(other)?;
        let output = value::output(&mut opened, &self.tree.nodes[node]).map_err(other)?;
        Ok(match output {
            Output::Made(data) => data,
            Output::Raw(start, end) => opened.bytes(start, end - start).map_err(other)?,
        })
    }

    /// The value of the entry `path` on one line, cut at `chars` (JSON Browser's Ctrl+G).
    pub fn value_line(&self, path: &str, chars: usize) -> Result<String, Error> {
        let node = self.node(path)?;
        let mut opened = self.tree.source.open().map_err(other)?;
        let output = value::output(&mut opened, &self.tree.nodes[node]).map_err(other)?;
        let mut piece = vec![0; chars.saturating_mul(4)];
        let read = value::read(&mut opened, &output, 0, &mut piece).map_err(other)?;
        Ok(value::one_line(
            &String::from_utf8_lossy(&piece[..read]),
            chars,
        ))
    }

    /// What names the entry `path` outside the panel: a JSON pointer (RFC 6901: the panel's names are
    /// escaped as it writes them), for XML an XPath (`text()` and `comment()` for those files).
    pub fn pointer(&self, path: &str) -> String {
        let path = if path.is_empty() { "/" } else { path };
        match self.tree.format {
            Format::Json if path == "/" => String::new(),
            Format::Json => path.to_string(),
            Format::Xml => (path.split('/'))
                .map(|name| {
                    let own = |of: &str, as_xpath: &str| {
                        (name.strip_prefix(of)).map(|place| format!("{as_xpath}{place}"))
                    };
                    (own(xml::TEXT, "text()"))
                        .or_else(|| own(xml::COMMENT, "comment()"))
                        .unwrap_or_else(|| name.to_string())
                })
                .collect::<Vec<_>>()
                .join("/"),
        }
    }

    /// The extension a folder `node` written out to a file has.
    pub fn extension(&self, node: usize) -> &'static str {
        match self.tree.nodes[node].kind {
            Kind::Object | Kind::Array => ".json",
            Kind::Element => ".xml",
            _ => ".txt",
        }
    }

    /// Where the panel goes for the entry `path`: the folder itself, or a file's folder with the cursor
    /// on it.
    pub fn place(&self, path: &str) -> Result<(String, Option<String>), Error> {
        let node = self.node(path)?;
        if node == 0 || self.is_folder(node) {
            return Ok((self.tree.path_in(path, None), None));
        }
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        Ok((self.tree.path_in(folder, None), Some(name.to_string())))
    }
}

/// A pointer typed by the user (`/a/b`, `a/b`) as the panel's path.
pub fn path_of_pointer(pointer: &str) -> String {
    let path = pointer.trim().trim_end_matches('/');
    match path.strip_prefix('/') {
        Some(_) => path.to_string(),
        None => format!("/{path}"),
    }
}

fn not_there(path: &str) -> Error {
    Error::new(
        ErrorKind::NotFound,
        msg!(NotThere, "\"{}\" is not in the document").fill(&[&path]),
    )
}

fn other(error: std::io::Error) -> Error {
    Error::new(ErrorKind::Other, error.to_string())
}

#[cfg(test)]
#[path = "document_tests.rs"]
pub(crate) mod tests;
