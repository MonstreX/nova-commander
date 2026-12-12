//! The files' stubs: what `std` does the same everywhere is done, the rest is unsupported.

use std::io;
use std::path::{Path, PathBuf};

/// Linux's file systems tell names apart by case.
pub const NAMES_DIFFER_BY_CASE: bool = true;

/// The marks are Windows' own: nothing to add here.
pub fn add_marks(_path: &Path, _attributes: crate::platform::files::Attributes) -> io::Result<()> {
    Ok(())
}

/// Whether `name` is one name in a folder.
pub fn is_plain_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\0'])
}

/// Unix takes names as they are.
pub fn exact_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// Unix links are told by `std` (`symlink_metadata`); there are no reparse tags.
pub fn reparse_tag(_path: &Path) -> Option<u32> {
    None
}

pub fn link_target(link: &Path) -> io::Result<PathBuf> {
    std::fs::read_link(link)
}

pub fn may_be_held(_error: &io::Error) -> bool {
    false
}

pub fn file_holders(_paths: &[&Path]) -> crate::platform::files::Holders {
    crate::platform::files::Holders::default()
}

pub fn alternate_streams(_path: &Path) -> Vec<(String, u64)> {
    Vec::new()
}
