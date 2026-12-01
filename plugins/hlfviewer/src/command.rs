//! `hlf:` typed in the command line (FAR's HlfViewer `OpenW` with `OPEN_COMMANDLINE`): `hlf:file
//! [topic]` a help file's topic, `hlf:topic` or `hlf:@topic` the program's own, `hlf:{plugin}
//! [topic]` a plugin's (FAR's GUID: a plugin here is known by its name), nothing: its own "cmd".

use std::path::{Path, PathBuf};

/// What `hlf:` asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// Nothing typed: how to use it (its own topic "cmd").
    Usage,
    /// The program's own help at the topic (empty: its contents).
    Program(String),
    /// The plugin's help (its folder's name) at the topic (none: its contents).
    Plugin(String, Option<String>),
    /// A help file (a name as typed, maybe without a folder) at the topic (none: its contents).
    File(String, Option<String>),
}

/// FAR's parsing: a name (in quotes when it has blanks) and a topic after a blank, `@` before it
/// allowed; a name alone that starts with `@` is the program's topic. A topic after a quoted name is
/// taken too (FAR's loses it: its quote stops the name where the blank is looked for).
#[must_use]
pub fn parse(command: &str) -> Asked {
    let command = command.trim();
    if command.is_empty() {
        return Asked::Usage;
    }
    let (name, rest) = match command.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
        None => command.split_once(' ').unwrap_or((command, "")),
    };
    let topic = rest.trim();
    let topic = topic.strip_prefix('@').unwrap_or(topic).trim();
    let topic = (!topic.is_empty()).then(|| topic.to_string());
    match (name.strip_prefix('@'), topic.clone()) {
        (Some(own), None) => return Asked::Program(own.trim().to_string()),
        (Some(""), Some(topic)) => return Asked::Program(topic),
        _ => {}
    }
    match name
        .strip_prefix('{')
        .and_then(|name| name.strip_suffix('}'))
    {
        Some("") => Asked::Program(topic.unwrap_or_default()),
        Some(plugin) => Asked::Plugin(plugin.trim().to_string(), topic),
        None => Asked::File(name.to_string(), topic),
    }
}

/// `%NAME%` replaced by the environment's value (FAR's `ExpandEnvironmentStrings`); a name the
/// environment has not stays as it is.
#[must_use]
pub fn expand(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            break;
        };
        out.push_str(&rest[..start]);
        match std::env::var(&after[..end]) {
            Ok(value) if end > 0 => {
                out.push_str(&value);
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The help file `name` names (FAR's order): with a folder, that one (`%NAME%` expanded, a relative
/// one from `current`); without one, in `current`, then in the program's folder, then in the
/// plugins' folders and their subfolders (`program`'s `plugins`, by name in order). None when there is
/// no such file.
#[must_use]
pub fn locate(name: &str, current: &Path, program: &Path) -> Option<PathBuf> {
    let bare = Path::new(name).components().count() == 1 && !name.contains(['/', '\\']);
    if !bare {
        let path = current.join(expand(name));
        return path.is_file().then_some(path);
    }
    [current.join(name), program.join(name)]
        .into_iter()
        .find(|path| path.is_file())
        .or_else(|| search(&program.join("plugins"), name, 0))
}

/// The first file named `name` (any case, as FAR's masks) in `folder` or below, by name in order;
/// links not followed, eight levels at most.
fn search(folder: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    let mut entries: Vec<_> = std::fs::read_dir(folder).ok()?.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    let named = |entry: &std::fs::DirEntry| {
        let file = entry.file_type().is_ok_and(|kind| kind.is_file());
        file && entry.file_name().to_string_lossy().to_lowercase() == name.to_lowercase()
    };
    if let Some(found) = entries.iter().find(|entry| named(entry)) {
        return Some(found.path());
    }
    if depth >= 8 {
        return None;
    }
    (entries.iter())
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .find_map(|entry| search(&entry.path(), name, depth + 1))
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;
