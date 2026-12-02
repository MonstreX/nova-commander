//! The files a command works on (Integrity Checker's `GetSelectedFiles`): the panel's selected items (the
//! one under the cursor when none is), a folder's files at every depth when asked (its links to folders
//! not followed, its folders that cannot be read passed over), each named relative to the panel's folder.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use nc_plugin_sdk::PanelItem;

/// A file to sum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    /// Its name relative to the panel's folder, with the system's separators.
    pub shown: String,
    pub size: u64,
}

/// The files of `items` (a panel's selected ones), in their order, a folder's in its name order when
/// `recursive`; none when `stop` says so while reading.
pub fn targets(
    items: &[PanelItem],
    recursive: bool,
    stop: &dyn Fn() -> bool,
) -> Option<Vec<Target>> {
    let mut found = Vec::new();
    for item in items.iter().filter(|item| !item.parent && item.name != ".") {
        let Some(path) = item.path.as_deref().map(PathBuf::from) else {
            continue;
        };
        if !item.folder {
            let size = std::fs::metadata(&path).map_or(item.size, |metadata| metadata.len());
            found.push(Target {
                path,
                shown: item.name.clone(),
                size,
            });
        } else if recursive {
            folder_files(&path, &item.name, &mut found, stop)?;
        }
    }
    Some(found)
}

/// The files under `folder` (shown as `shown`) at every depth.
fn folder_files(
    folder: &Path,
    shown: &str,
    found: &mut Vec<Target>,
    stop: &dyn Fn() -> bool,
) -> Option<()> {
    if stop() {
        return None;
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Some(());
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let inner = format!("{shown}{MAIN_SEPARATOR}{name}");
        if kind.is_dir() {
            folder_files(&entry.path(), &inner, found, stop)?;
        } else if !kind.is_symlink() || entry.path().is_file() {
            let size = std::fs::metadata(entry.path()).map_or(0, |metadata| metadata.len());
            found.push(Target {
                path: entry.path(),
                shown: inner,
                size,
            });
        }
    }
    Some(())
}

/// A path shortened to `width` characters with `...` in its middle (FAR's `TruncPathStr`): the start
/// up to its first separator kept when it fits, the end as much as fits.
pub fn shortened(path: &str, width: usize) -> String {
    let count = path.chars().count();
    if count <= width || width < 8 {
        return path.to_string();
    }
    let head: String = match path.find(['\\', '/']) {
        Some(at) if path[..=at].chars().count() + 3 < width / 2 => path[..=at].to_string(),
        _ => String::new(),
    };
    let room = width - head.chars().count() - 3;
    let tail: String = path.chars().skip(count - room).collect();
    format!("{head}...{tail}")
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
