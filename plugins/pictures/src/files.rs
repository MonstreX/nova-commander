//! The panel's files the window goes through (PictureView's `GetNextItemRawIdx`): the files of the
//! panel's folder in its order, folders and `..` left out, the one shown and the next or the previous
//! picture - those of the ignored extensions and those no decoder reads skipped, round the ends with
//! loop jumping - or the first and the last; the marks as the panel has them. A file of a plugin's
//! panel (an archive's, U13a) is a picture by its name until it is copied to the disk (`fetch`).

use std::path::{Path, PathBuf};

/// Where a file of the panel is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Place {
    /// On a disk, at its path.
    #[default]
    Disk,
    /// In its plugin's panel: its path its name alone, the file to be copied first.
    Panel,
    /// The program's copy at its path (one gone is copied anew).
    Copy,
    /// No picture, or a file that could not be copied: passed by.
    Never,
}

/// A file of the panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    /// Its name as the panel has it (the one marked and the cursor put on).
    pub name: String,
    pub marked: bool,
    pub place: Place,
}

impl Item {
    /// Whether its file can be read at its path now.
    pub fn is_here(&self) -> bool {
        match self.place {
            Place::Disk => true,
            Place::Copy => self.path.is_file(),
            Place::Panel | Place::Never => false,
        }
    }
}

/// The files and the one shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Files {
    pub items: Vec<Item>,
    pub at: usize,
}

/// Where to go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Go {
    Next,
    Previous,
    First,
    Last,
}

impl Files {
    /// The file at `path` alone (one not of the panel's folder).
    pub fn single(path: &Path) -> Self {
        let name =
            (path.file_name()).map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        Self {
            items: vec![Item {
                path: path.to_path_buf(),
                name,
                marked: false,
                place: Place::Disk,
            }],
            at: 0,
        }
    }

    /// The panel's `items` (name, its path, folder, marked), `path` among them the one shown; it alone
    /// when it is not there.
    pub fn of_panel(items: Vec<Item>, path: &Path) -> Self {
        match items.iter().position(|item| item.path == path) {
            Some(at) => Self { items, at },
            None => Self::single(path),
        }
    }

    pub fn current(&self) -> Option<&Item> {
        self.items.get(self.at)
    }

    /// The candidates' places in the order `go` looks at them: next and previous from the one shown
    /// (round the ends when `round`), the first and the last from their end.
    fn order(&self, go: Go, round: bool) -> Vec<usize> {
        let count = self.items.len();
        let after: Vec<usize> = (self.at + 1..count).collect();
        let before: Vec<usize> = (0..self.at).rev().collect();
        match go {
            Go::Next if round => after.into_iter().chain(0..self.at).collect(),
            Go::Next => after,
            Go::Previous if round => before
                .into_iter()
                .chain((self.at + 1..count).rev())
                .collect(),
            Go::Previous => before,
            Go::First => (0..count).filter(|&at| at != self.at).collect(),
            Go::Last => (0..count).rev().filter(|&at| at != self.at).collect(),
        }
    }

    /// The place of the picture `go` leads to: the first `is_picture` takes; none past the end. The
    /// first and the last stop at the one shown.
    pub fn find(&self, go: Go, round: bool, is_picture: &dyn Fn(&Item) -> bool) -> Option<usize> {
        let order = self.order(go, round);
        let stop = |at: &usize| {
            matches!(go, Go::First if *at > self.at) || matches!(go, Go::Last if *at < self.at)
        };
        order
            .into_iter()
            .take_while(|at| !stop(at))
            .find(|&at| is_picture(&self.items[at]))
    }

    /// The shown file's number from 1 among those `counts` takes, and how many it takes (PictureView's
    /// `\I`, its "ready items").
    pub fn index(&self, counts: &dyn Fn(&Path) -> bool) -> (usize, usize) {
        let counted: Vec<bool> = self.items.iter().map(|item| counts(&item.path)).collect();
        let before = counted.iter().take(self.at).filter(|on| **on).count();
        let all = counted.iter().filter(|on| **on).count();
        (before + 1, all.max(before + 1))
    }
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
