//! A help link's form, made and read in one place (review R1v E8): `:Topic` the program's file's topic,
//! `<path\>Topic` another file's (FAR's `help::make_link`), anything else a topic of the file shown.

use std::path::{Path, PathBuf};

use super::{CONTENTS, EXTENSION};

/// A plugin's help topic as a link (FAR's `help::make_topic`): `:Topic` the program's and
/// `<folder\>Topic` as they are, another one in the file of the plugin's `folder`; none for an empty one
/// (no help).
pub fn compose(folder: &str, topic: &str) -> Option<String> {
    if topic.is_empty() {
        return None;
    }
    if topic.starts_with(':') || topic.starts_with('<') {
        return Some(topic.to_string());
    }
    let separator = std::path::MAIN_SEPARATOR;
    let folder = folder.trim_end_matches(separator);
    Some(format!("<{folder}{separator}>{topic}"))
}

/// Whether `place` names a help file itself (told by its name: no look at a disk that may not answer,
/// review R1v B2), not a folder whose file is chosen by the language.
pub fn is_help_file(place: &Path) -> bool {
    place
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION))
}

/// A link's place and topic: `<path\>Topic` (a module's path: its folder; a `.hlf` file's: the file
/// itself, FAR's `FHELP_CUSTOMFILE`; a relative one from the current place's folder; no topic: the
/// contents), `:Topic` the `program`'s, else the `current` place's.
pub fn parse(link: &str, current: &Path, program: &Path) -> (PathBuf, String) {
    if let Some(rest) = link.strip_prefix('<')
        && let Some((path, topic)) = rest.split_once('>')
    {
        let path = Path::new(path);
        let folder = match path.extension() {
            _ if path.as_os_str().to_string_lossy().ends_with(['\\', '/']) => path.to_path_buf(),
            Some(_) if !is_help_file(path) => path.parent().unwrap_or(path).to_path_buf(),
            _ => path.to_path_buf(),
        };
        // A file opened as itself (hlfviewer's): its links from its folder, as FAR's `strHelpPath`.
        let base = match is_help_file(current) {
            true => current.parent().unwrap_or(current),
            false => current,
        };
        let folder = match folder.is_absolute() {
            true => folder,
            false => base.join(folder),
        };
        let topic = if topic.is_empty() { CONTENTS } else { topic };
        return (folder, topic.to_string());
    }
    match link.strip_prefix(':') {
        Some(topic) => (program.to_path_buf(), topic.to_string()),
        None => (current.to_path_buf(), link.to_string()),
    }
}
