//! The panel's folders made of a torrent's paths. The names come from anywhere: one that would not be a
//! single name in a folder (a separator, `..`) is changed, two entries of one name are told apart.

use std::collections::HashMap;

use nc_plugin_sdk::FileEntry;

use crate::torrent::Torrent;

/// What an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Folder,
    /// A file the torrent names: its data is not here.
    File,
    /// The file of what the torrent tells.
    Info,
}

#[derive(Debug)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    /// A folder's: of all under it.
    pub size: u64,
    parent: usize,
    children: Vec<usize>,
}

/// The entries, the root the first.
#[derive(Debug)]
pub struct Tree {
    entries: Vec<Entry>,
    /// The entries by their folder and the name shown.
    shown: HashMap<(usize, String), usize>,
    /// The folders by the folder they are in and the torrent's name for them.
    folders: HashMap<(usize, String), usize>,
    /// The next number for a name met again.
    repeats: HashMap<(usize, String), u32>,
}

/// `name` as one entry's name.
pub fn plain(name: &str) -> String {
    let name: String = (name.chars())
        .map(|ch| match ch {
            '/' | '\\' => '_',
            ch if ch.is_control() => '_',
            ch => ch,
        })
        .collect();
    match name.as_str() {
        "" | "." | ".." => "_".repeat(name.len().max(1)),
        _ => name,
    }
}

impl Tree {
    /// The torrent's files under its name, with the info file `info` of `info_size` bytes before them.
    pub fn new(torrent: &Torrent, info: &str, info_size: u64) -> Self {
        let root = Entry {
            name: String::new(),
            kind: Kind::Folder,
            size: 0,
            parent: 0,
            children: Vec::new(),
        };
        let mut tree = Self {
            entries: vec![root],
            shown: HashMap::new(),
            folders: HashMap::new(),
            repeats: HashMap::new(),
        };
        tree.add(0, info, Kind::Info, info_size);
        let top = match torrent.folder {
            true => tree.folder(0, &plain(&torrent.name)),
            false => 0,
        };
        for item in &torrent.files {
            let Some((name, folders)) = item.path.split_last() else {
                continue;
            };
            let folder = |at, name: &String| tree.folder(at, &plain(name));
            let at = folders.iter().fold(top, folder);
            tree.add(at, &plain(name), Kind::File, item.size);
        }
        tree.sum();
        tree
    }

    /// The folder `name` in the folder `parent`, made when it is not there.
    fn folder(&mut self, parent: usize, name: &str) -> usize {
        let key = (parent, name.to_string());
        if let Some(there) = self.folders.get(&key) {
            return *there;
        }
        let made = self.add(parent, name, Kind::Folder, 0);
        self.folders.insert(key, made);
        made
    }

    /// A new entry, shown by a name of its own.
    fn add(&mut self, parent: usize, name: &str, kind: Kind, size: u64) -> usize {
        let mut shown = name.to_string();
        while self.shown.contains_key(&(parent, shown.clone())) {
            let next = self.repeats.entry((parent, name.to_string())).or_insert(2);
            shown = format!("{name} ({next})");
            *next += 1;
        }
        let index = self.entries.len();
        self.shown.insert((parent, shown.clone()), index);
        self.entries[parent].children.push(index);
        self.entries.push(Entry {
            name: shown,
            kind,
            size,
            parent,
            children: Vec::new(),
        });
        index
    }

    /// The folders' sizes: an entry comes after the folder it is in.
    fn sum(&mut self) {
        for index in (1..self.entries.len()).rev() {
            let (size, parent) = (self.entries[index].size, self.entries[index].parent);
            let folder = &mut self.entries[parent];
            folder.size = folder.size.saturating_add(size);
        }
    }

    /// The entry at the panel's path.
    pub fn find(&self, path: &str) -> Option<&Entry> {
        let mut names = path.split('/').filter(|name| !name.is_empty());
        let index = names.try_fold(0, |at, name| {
            self.shown.get(&(at, name.to_string())).copied()
        });
        Some(&self.entries[index?])
    }

    /// A folder's entries.
    pub fn list(&self, folder: &Entry) -> Vec<FileEntry> {
        let child = |index: &usize| self.entries[*index].listed();
        folder.children.iter().map(child).collect()
    }
}

impl Entry {
    pub fn listed(&self) -> FileEntry {
        let mut entry = match self.kind {
            Kind::Folder => FileEntry::folder(self.name.clone()),
            Kind::File | Kind::Info => FileEntry::file(self.name.clone(), self.size),
        };
        entry.size = self.size;
        entry
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::torrent::Item;

    fn tree(folder: bool, files: &[(&[&str], u64)]) -> Tree {
        let item = |(path, size): &(&[&str], u64)| Item {
            path: path.iter().map(ToString::to_string).collect(),
            size: *size,
        };
        let torrent = Torrent {
            name: "top".to_string(),
            folder,
            files: files.iter().map(item).collect(),
            ..Torrent::default()
        };
        Tree::new(&torrent, "info.txt", 7)
    }

    fn names(tree: &Tree, path: &str) -> Vec<(String, u64)> {
        let folder = tree.find(path).unwrap();
        let listed = tree.list(folder).into_iter();
        listed.map(|entry| (entry.name, entry.size)).collect()
    }

    fn shown(entries: &[(&str, u64)]) -> Vec<(String, u64)> {
        let own = |(name, size): &(&str, u64)| ((*name).to_string(), *size);
        entries.iter().map(own).collect()
    }

    #[test]
    fn files_under_the_torrents_name() {
        let tree = tree(
            true,
            &[(&["a"], 1), (&["s", "b"], 2), (&["s", "t", "c"], 4)],
        );
        assert_eq!(names(&tree, "/"), shown(&[("info.txt", 7), ("top", 7)]));
        assert_eq!(names(&tree, "/top"), shown(&[("a", 1), ("s", 6)]));
        assert_eq!(names(&tree, "/top/s"), shown(&[("b", 2), ("t", 4)]));
        assert_eq!(tree.find("/top/s/b").unwrap().kind, Kind::File);
        assert_eq!(tree.find("info.txt").unwrap().kind, Kind::Info);
        assert!(tree.find("/top/none").is_none());
        assert!(tree.find("/top/s").unwrap().listed().is_dir);
        assert!(!tree.find("/top/a").unwrap().listed().is_dir);
    }

    #[test]
    fn one_file_has_no_folder() {
        let tree = tree(false, &[(&["top"], 3)]);
        assert_eq!(names(&tree, ""), shown(&[("info.txt", 7), ("top", 3)]));
    }

    #[test]
    fn one_name_is_one_entry() {
        let files: [(&[&str], u64); 5] = [
            (&["a"], 1),
            (&["a"], 2),
            (&["a (2)"], 3),
            (&["a", "x"], 4),
            (&["a", "y"], 5),
        ];
        let tree = tree(true, &files);
        let expected = [("a", 1), ("a (2)", 2), ("a (2) (2)", 3), ("a (3)", 9)];
        assert_eq!(names(&tree, "/top"), shown(&expected));
        assert_eq!(names(&tree, "/top/a (3)"), shown(&[("x", 4), ("y", 5)]));
        let named = super::Tree::new(
            &Torrent {
                files: vec![Item {
                    path: vec!["info.txt".to_string()],
                    size: 1,
                }],
                ..Torrent::default()
            },
            "info.txt",
            7,
        );
        assert_eq!(named.find("/info.txt").unwrap().kind, Kind::Info);
        assert_eq!(named.find("/info.txt (2)").unwrap().kind, Kind::File);
    }

    #[test]
    fn no_name_leaves_its_folder() {
        let names = ["..", ".", "", "a/b\\c", "a\nb", "..."];
        let shown = names.map(plain);
        assert_eq!(shown, ["__", "_", "_", "a_b_c", "a_b", "..."]);
        let tree = tree(true, &[(&["..", "..", "x"], 1)]);
        assert!(tree.find("/top/__/__/x").is_some());
    }
}
