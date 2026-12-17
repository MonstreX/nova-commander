//! What a `.torrent` tells (BEP 3; the v2 and hybrid ones of BEP 52): its files with their sizes, the
//! trackers, the info hashes, the rest an info file shows.

use nc_plugin_sdk::system::from_code_page;
use sha1::Digest;

use crate::bencode::{self, Bad, Node};

/// How many bytes the files' paths of a v2 torrent may take: each file has its folders' names again, so a
/// small file of deep folders and many files would take far more than it has.
const MOST_PATHS: u64 = 256 << 20;

/// A file the torrent names, by its path in the torrent's folder (a torrent of one file: its name).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub path: Vec<String>,
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Torrent {
    pub name: String,
    /// The files are in a folder of the torrent's name.
    pub folder: bool,
    pub files: Vec<Item>,
    pub piece_length: u64,
    pub pieces: u64,
    /// The info hashes in hexadecimal.
    pub v1: Option<String>,
    pub v2: Option<String>,
    /// The trackers by their tiers.
    pub trackers: Vec<Vec<String>>,
    pub web_seeds: Vec<String>,
    /// The DHT nodes, `host:port`.
    pub nodes: Vec<String>,
    pub comment: String,
    pub created_by: String,
    /// Seconds since 1970.
    pub created: Option<i64>,
    pub private: bool,
    pub source: String,
}

impl Torrent {
    pub fn size(&self) -> u64 {
        let add = |sum: u64, item: &Item| sum.saturating_add(item.size);
        self.files.iter().fold(0, add)
    }
}

/// Why a file is not shown as a torrent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// No bencode from this byte on.
    Broken(usize),
    /// Bencode with no files of a torrent in it.
    NoTorrent,
}

impl From<Bad> for Failure {
    fn from(Bad(at): Bad) -> Self {
        Self::Broken(at)
    }
}

/// The texts are UTF-8; an old torrent's are the system's code page (Torrent Info's `CP_ACP`).
fn text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => from_code_page(bytes, false),
    }
}

/// The text of the key, empty without it; `<key>.utf-8` first, as old programs wrote both.
fn text_of(node: &Node, key: &str) -> String {
    let exact = node.get(&format!("{key}.utf-8")).and_then(Node::bytes);
    let bytes = exact.or_else(|| node.get(key).and_then(Node::bytes));
    bytes.map_or_else(String::new, text)
}

/// One text or a list of them.
fn texts(node: Option<&Node>) -> Vec<String> {
    let Some(node) = node else {
        return Vec::new();
    };
    let single = node.bytes().map(text);
    let list = node.items().iter().filter_map(Node::bytes).map(text);
    (single.into_iter().chain(list))
        .filter(|text| !text.is_empty())
        .collect()
}

fn size_of(node: &Node) -> Option<u64> {
    u64::try_from(node.get("length")?.int()?).ok()
}

/// A padding file (BEP 47), there for the pieces only.
fn is_padding(node: &Node) -> bool {
    let marks = node.get("attr").and_then(Node::bytes);
    marks.is_some_and(|marks| marks.contains(&b'p'))
}

/// The files of a v1 torrent: the list, or the one file it is.
fn listed(info: &Node, name: &str) -> Option<(bool, Vec<Item>)> {
    if let Some(size) = size_of(info) {
        let path = vec![name.to_string()];
        return Some((false, vec![Item { path, size }]));
    }
    let item = |node: &Node| {
        let exact = node.get("path.utf-8").or_else(|| node.get("path"))?;
        let path: Option<Vec<String>> = (exact.items().iter())
            .map(|name| name.bytes().map(text))
            .collect();
        let path = path.filter(|path| !path.is_empty())?;
        let size = size_of(node)?;
        Some(Item { path, size })
    };
    let files = info.get("files")?.items().iter();
    let files: Option<Vec<Item>> = files.filter(|node| !is_padding(node)).map(item).collect();
    Some((true, files?))
}

/// What a file's path takes, its names and their places.
fn cost(path: &[String]) -> u64 {
    let names = path
        .iter()
        .map(|name| name.len() + std::mem::size_of::<String>());
    u64::try_from(names.sum::<usize>() + std::mem::size_of::<Item>()).unwrap_or(u64::MAX)
}

/// The files of a v2 torrent's tree: a folder's entries by their names, a file's (its length a must)
/// under the empty one; none when they would take more than `left` bytes.
fn tree(node: &Node, path: &mut Vec<String>, files: &mut Vec<Item>, left: &mut u64) -> Option<()> {
    for (name, entry) in node.entries() {
        if name.is_empty() {
            let size = size_of(entry)?;
            *left = left.checked_sub(cost(path))?;
            let path = path.clone();
            files.push(Item { path, size });
            continue;
        }
        path.push(text(name));
        tree(entry, path, files, left)?;
        path.pop();
    }
    Some(())
}

/// The files of a v2 torrent: one at the top named as the torrent is the torrent itself.
fn treed(info: &Node, name: &str) -> Option<(bool, Vec<Item>)> {
    let mut files = Vec::new();
    tree(
        info.get("file tree")?,
        &mut Vec::new(),
        &mut files,
        &mut MOST_PATHS.clone(),
    )?;
    files.retain(|item| !item.path.is_empty());
    let single = matches!(files.as_slice(), [only] if only.path == [name]);
    Some((!single, files))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The trackers' tiers; the one of an old torrent when there is no list.
fn trackers(root: &Node) -> Vec<Vec<String>> {
    let tiers = root.get("announce-list").map_or(&[][..], Node::items);
    let tiers: Vec<Vec<String>> = (tiers.iter().map(|tier| texts(Some(tier))))
        .filter(|tier| !tier.is_empty())
        .collect();
    let single = texts(root.get("announce"));
    match tiers.is_empty() && !single.is_empty() {
        true => vec![single],
        false => tiers,
    }
}

fn nodes(root: &Node) -> Vec<String> {
    let nodes = root.get("nodes").map_or(&[][..], Node::items);
    let node = |node: &Node| match node.items() {
        [host, port] => Some(format!("{}:{}", text(host.bytes()?), port.int()?)),
        _ => None,
    };
    nodes.iter().filter_map(node).collect()
}

/// The torrent of a file's bytes.
pub fn parse(data: &[u8]) -> Result<Torrent, Failure> {
    let root = bencode::parse(data)?;
    let info = root.get("info").ok_or(Failure::NoTorrent)?;
    let name = text_of(info, "name");
    let second = info.get("meta version").and_then(Node::int) == Some(2);
    let pieces = info.get("pieces").and_then(Node::bytes);
    let files = listed(info, &name).or_else(|| treed(info, &name));
    let (folder, files) = files.ok_or(Failure::NoTorrent)?;
    let piece_length = info.get("piece length").and_then(Node::int);
    let piece_length = piece_length.map_or(0, |length| u64::try_from(length).unwrap_or(0));
    let counted = |item: &Item| item.size.div_ceil(piece_length.max(1));
    let pieces_count = match pieces {
        Some(sums) => u64::try_from(sums.len() / 20).unwrap_or(0),
        None if piece_length == 0 => 0,
        None => files.iter().map(counted).fold(0, u64::saturating_add),
    };
    let mut web_seeds = texts(root.get("url-list"));
    web_seeds.extend(texts(root.get("httpseeds")));
    Ok(Torrent {
        folder,
        files,
        piece_length,
        pieces: pieces_count,
        v1: (pieces.is_some() || !second).then(|| hex(&sha1::Sha1::digest(info.raw))),
        v2: second.then(|| hex(&sha2::Sha256::digest(info.raw))),
        trackers: trackers(&root),
        web_seeds,
        nodes: nodes(&root),
        comment: text_of(&root, "comment"),
        created_by: text_of(&root, "created by"),
        created: root.get("creation date").and_then(Node::int),
        private: info.get("private").and_then(Node::int) == Some(1),
        source: text_of(info, "source"),
        name,
    })
}

#[cfg(test)]
#[path = "torrent_tests.rs"]
pub(crate) mod tests;
