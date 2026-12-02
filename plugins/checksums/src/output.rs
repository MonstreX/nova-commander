//! Hash lists saved as Integrity Checker saves them (`SaveList`, `SaveListSeparate`, `SaveListEachDir`):
//! one list; a list beside each file (its name and the sum's extension); a list in each folder
//! (`hashlist` and the extension) - the names in a list beside its files without their folders. Each
//! file is written whole under a temporary name first, flushed to the disk, then put in its place: one
//! that fails (or a crash before the rename) leaves the old list as it was.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::list::{Entry, last_part, text_of};

/// The file name of a folder's list, before its extension.
pub const FOLDER_LIST: &str = "hashlist";

/// `bytes` written to `path`: under a temporary name in its folder, synced, then renamed over it.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let temporary = path.with_file_name(format!(".{}.~checksums", name.unwrap_or_default()));
    let written = std::fs::File::create(&temporary).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    written
        .and_then(|()| std::fs::rename(&temporary, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&temporary);
        })
}

/// The lists to write: each file's place and its entries, names bare (without folders) when `bare`.
pub type Lists = Vec<(PathBuf, Vec<Entry>, bool)>;

/// One list at `path`.
pub fn single(path: &Path, entries: &[Entry]) -> Lists {
    vec![(path.to_path_buf(), entries.to_vec(), false)]
}

/// A list beside each file: `folder` joined with its name and the sum's extension.
pub fn separate(folder: &Path, entries: &[Entry]) -> Lists {
    (entries.iter())
        .map(|entry| {
            let name = format!("{}{}", entry.name, entry.algorithm.extension());
            (folder.join(name), vec![entry.clone()], true)
        })
        .collect()
}

/// A list in each folder of the files, `hashlist` and the sum's extension, in the folders' order.
pub fn folders(folder: &Path, entries: &[Entry]) -> Lists {
    let mut lists: BTreeMap<PathBuf, Vec<Entry>> = BTreeMap::new();
    for entry in entries {
        let inner = entry.name.len() - last_part(&entry.name).len();
        let list = format!("{FOLDER_LIST}{}", entry.algorithm.extension());
        let place = folder.join(&entry.name[..inner]).join(list);
        lists.entry(place).or_default().push(entry.clone());
    }
    (lists.into_iter())
        .map(|(place, entries)| (place, entries, true))
        .collect()
}

/// The lists written, each text made bytes by `encode` (none: it cannot be): how many were, the places
/// of those that failed.
pub fn write_lists(
    lists: &Lists,
    encode: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> (usize, Vec<PathBuf>) {
    let mut written = (0, Vec::new());
    for (place, entries, bare) in lists {
        let bytes = encode(&text_of(entries, *bare));
        match bytes.map(|bytes| write_whole(place, &bytes)) {
            Some(Ok(())) => written.0 += 1,
            _ => written.1.push(place.clone()),
        }
    }
    written
}

/// Whether a file may be made at `path` (`CanCreateFile`): its folder takes a new file there.
pub fn can_create(path: &Path) -> bool {
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path);
    match made {
        Ok(file) => {
            drop(file);
            std::fs::remove_file(path).is_ok()
        }
        Err(_) => false,
    }
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
