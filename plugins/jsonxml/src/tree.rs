//! A parsed document as the panel shows it: its nodes with the names the panel gives them (unique in
//! their folder), where each one is in the source, and how big what it writes out is. JSON's objects and
//! arrays and XML's elements with more than text are folders; the values are files.

use std::collections::{HashMap, HashSet};

use crate::source::Source;

/// What a node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Object,
    Array,
    /// A JSON string: the source has it with its quotes and escapes.
    Str,
    /// A JSON number, `true`, `false` or `null`, as the source has it.
    Plain,
    /// An XML element with attributes or children: the source has it whole.
    Element,
    /// An XML element with text only: the source's range is its text.
    Leaf,
    /// An XML attribute: its value kept in the node.
    Attribute,
    /// XML text, `CDATA` sections and references among it.
    Text,
    /// An XML comment: the source's range is between `<!--` and `-->`.
    Comment,
}

impl Kind {
    pub fn is_container(self) -> bool {
        matches!(self, Self::Object | Self::Array | Self::Element)
    }
}

/// The document's format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Json,
    Xml,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub kind: Kind,
    /// Its bytes in the source (see [`Kind`]).
    pub start: u64,
    pub end: u64,
    /// The bytes it writes out as a file: a value unescaped, a folder as the source has it.
    pub size: u64,
    pub children: Vec<usize>,
    /// The children in their names' order (an array's none: they are found by their index).
    pub sorted: Vec<usize>,
    /// An attribute's value.
    pub value: Option<Box<str>>,
    /// A JSON member's key, when the panel shows it by another name ([`key_name`], [`unique_names`]).
    pub key: Option<Box<str>>,
}

impl Node {
    pub fn new(name: String, kind: Kind, start: u64) -> Self {
        Self {
            name,
            kind,
            start,
            end: start,
            size: 0,
            children: Vec::new(),
            sorted: Vec::new(),
            value: None,
            key: None,
        }
    }

    /// The key the document has for it: a JSON member's own, else the name.
    pub fn key(&self) -> &str {
        self.key.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    pub format: Format,
    pub source: Source,
    /// The root is the first.
    pub nodes: Vec<Node>,
}

impl Tree {
    /// The node at `path` (`/`-separated names; `/` the root).
    pub fn find(&self, path: &str) -> Option<usize> {
        let mut node = 0;
        for name in path.split('/').filter(|name| !name.is_empty()) {
            node = self.child(node, name)?;
        }
        Some(node)
    }

    /// The child of `folder` named `name`: an array's by its index, the others' by their names' order.
    pub fn child(&self, folder: usize, name: &str) -> Option<usize> {
        let node = self.nodes.get(folder)?;
        let named = |child: &usize| self.nodes[*child].name == name;
        if node.kind == Kind::Array {
            let index = name.parse::<usize>().ok()?;
            return node.children.get(index).copied().filter(named);
        }
        if node.sorted.len() != node.children.len() {
            return node.children.iter().copied().find(named);
        }
        let order = |child: &usize| self.nodes[*child].name.as_str().cmp(name);
        let at = node.sorted.binary_search_by(order).ok()?;
        Some(node.sorted[at])
    }

    /// The path of `node` from the root, `/` for the root; with `parent` (`..`) of its folder.
    pub fn path_in(&self, folder: &str, name: Option<&str>) -> String {
        let folder = folder.trim_end_matches('/');
        match name {
            Some(name) => format!("{folder}/{name}"),
            None if folder.is_empty() => "/".to_string(),
            None => folder.to_string(),
        }
    }
}

/// The names of `children` made unique in their folder: JSON's repeated keys get ` (2)`, ` (3)`... (the
/// next number no other key has); XML's repeated names all get their place among the ones of that name,
/// `item[1]`, `item[2]`, as XPath writes them (no XML name has a bracket). The children in their names'
/// order, for [`Tree::child`].
pub fn unique_names(nodes: &mut [Node], children: &[usize], format: Format) -> Vec<usize> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for &child in children {
        *counts.entry(nodes[child].name.clone()).or_default() += 1;
    }
    if counts.len() != children.len() {
        let mut taken: HashSet<String> = counts.keys().cloned().collect();
        let mut seen: HashMap<String, usize> = HashMap::new();
        for &child in children {
            let name = nodes[child].name.clone();
            if counts[&name] < 2 {
                continue;
            }
            let place = seen.entry(name.clone()).or_default();
            *place += 1;
            let renamed = match format {
                Format::Xml => format!("{name}[{place}]"),
                Format::Json if *place == 1 => continue,
                Format::Json => loop {
                    let next = format!("{name} ({place})");
                    if taken.insert(next.clone()) {
                        break next;
                    }
                    *place += 1;
                },
            };
            let node = &mut nodes[child];
            if format == Format::Json && node.key.is_none() {
                node.key = Some(name.into());
            }
            node.name = renamed;
        }
    }
    let mut sorted = children.to_vec();
    sorted.sort_unstable_by(|&one, &other| nodes[one].name.cmp(&nodes[other].name));
    sorted
}

/// A JSON key as a name of the panel and of a JSON pointer (RFC 6901): `~` written `~0`, `/` written
/// `~1`; an empty key `""`, a key `.` or `..` in quotes (the panel's own names).
pub fn key_name(key: &str) -> String {
    match key {
        "" | "." | ".." => format!("\"{key}\""),
        _ => key.replace('~', "~0").replace('/', "~1"),
    }
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;
