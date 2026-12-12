//! The files a command line's word or a dialog's path line may be completed to (FAR's `EnumFiles`):
//! the word's folder read, its names beginning as the word does; a dialog's folder read on a thread
//! of its own and kept for the next keys.

use crate::platform::files::AsText as _;
use std::fs::read_dir;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use crate::platform::files::{fold_case, paths};
use crate::terminal::Environment;

/// A folder of tens of thousands of files is no list to choose from.
const MOST_FILES: usize = 1000;

/// The folder part of a word, as typed, and what the name begins with.
fn split_word(word: &str) -> (&str, &str) {
    match word.rfind(paths::ends_folder_part) {
        Some(end) => word.split_at(end + 1),
        None => ("", word),
    }
}

/// Whether `text` starts with `start` as the system compares names (case aside on Windows).
fn starts_with_ignoring_case(text: &str, start: &str) -> bool {
    fold_case(text).starts_with(fold_case(start).as_ref())
}

/// The folder a word's folder part stands for: a bare `C:` means where the panel is on that drive when
/// the panel is on it. `None` for `C:sub\`, relative to a folder of that drive nobody here knows.
fn folder_to_read(dir: &Path, folder: &str) -> Option<PathBuf> {
    let drive: String = folder.chars().take(2).collect();
    let Some(root) = paths::bare_drive_root(&drive) else {
        return Some(dir.join(folder));
    };
    let rest = &folder[drive.len()..];
    if rest.starts_with(std::path::is_separator) {
        return Some(PathBuf::from(folder));
    }
    if !rest.is_empty() {
        return None;
    }
    let same_drive = starts_with_ignoring_case(&dir.text(), &root.text());
    Some(if same_drive { dir.to_path_buf() } else { root })
}

/// FAR's `EnumFiles`: what lies in the word's folder (variables expanded) and begins as the word does.
pub(super) fn files_for(word: &str, dir: &Path, environment: &Environment) -> Vec<String> {
    let (typed_folder, start) = split_word(word);
    let expanded = environment.expand(typed_folder);
    let Some(entries) = folder_to_read(dir, &expanded).and_then(|folder| read_dir(folder).ok())
    else {
        return Vec::new();
    };
    let names = entries
        .flatten()
        .map(|entry| entry.file_name().text().into_owned());
    matching(names, typed_folder, start)
}

/// The `names` beginning as `start`, sorted, at most [`MOST_FILES`], each after `typed_folder`.
fn matching(names: impl Iterator<Item = String>, typed_folder: &str, start: &str) -> Vec<String> {
    let mut names: Vec<String> = names
        .filter(|name| starts_with_ignoring_case(name, start))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.truncate(MOST_FILES);
    names
        .into_iter()
        .map(|name| format!("{typed_folder}{name}"))
        .collect()
}

/// How long a dialog's path line waits for its folder: a disk that does not answer by then lists no
/// files (FAR waits for it, the dialog stuck meanwhile).
const DIALOG_WAIT: std::time::Duration = std::time::Duration::from_millis(250);

/// How long a folder's names read for a dialog's path line serve the next keys.
const DIALOG_KEEP: std::time::Duration = std::time::Duration::from_secs(2);

/// The folder a dialog's path line read last: its names and when, or none while it is being read.
type Listing = (PathBuf, Option<(Vec<String>, std::time::Instant)>);
static DIALOG_FOLDER: std::sync::Mutex<Option<Listing>> = std::sync::Mutex::new(None);

/// FAR's `EnumFiles` for a dialog's path line (`DIF_EDITPATH`): the files and folders beginning as the
/// line does, its whole text the path (relative to `dir`). The folder is read once on a thread of its
/// own given [`DIALOG_WAIT`], its names serving the next keys for [`DIALOG_KEEP`]; a folder still being
/// read is not read again (review R1v.7: a thread and a whole folder each key, piled up on a dead
/// share). The line is not split into words nor quoted as FAR's is: a dialog's path line is one path.
pub(super) fn dialog_files(text: &str, dir: &Path) -> Vec<String> {
    let (typed_folder, start) = split_word(text);
    let expanded = Environment::default().expand(typed_folder);
    let Some(folder) = folder_to_read(dir, &expanded) else {
        return Vec::new();
    };
    let lock = || {
        DIALOG_FOLDER
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    match &*lock() {
        Some((read, Some((names, at)))) if *read == folder && at.elapsed() < DIALOG_KEEP => {
            return matching(names.iter().cloned(), typed_folder, start);
        }
        Some((read, None)) if *read == folder => return Vec::new(),
        _ => {}
    }
    *lock() = Some((folder.clone(), None));
    let (send, found) = mpsc::channel();
    let started = std::thread::Builder::new()
        .name("completion".to_string())
        .spawn(move || {
            let names: Vec<String> = (read_dir(&folder).into_iter().flatten().flatten())
                .map(|entry| entry.file_name().text().into_owned())
                .collect();
            let mut kept = DIALOG_FOLDER
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *kept = Some((folder, Some((names.clone(), std::time::Instant::now()))));
            drop(kept);
            // Nobody left to tell: the dialog stopped waiting.
            let _ = send.send(names);
        });
    let names = match started {
        Ok(_) => found.recv_timeout(DIALOG_WAIT).unwrap_or_default(),
        Err(_) => {
            *lock() = None;
            Vec::new()
        }
    };
    matching(names.into_iter(), typed_folder, start)
}

#[cfg(test)]
#[path = "completion_files_tests.rs"]
mod tests;
