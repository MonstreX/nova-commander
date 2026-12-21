//! Names and paths of the panel: `/<phone>/<storage>/<folder>/<file>`, by what the phones call things.

use std::collections::HashSet;

/// `path` without a slash at its end; the top is `/`.
pub fn folder(path: &str) -> &str {
    match path.trim_end_matches('/') {
        "" => "/",
        path => path,
    }
}

/// `path` with a slash at its end.
pub fn slashed(path: &str) -> String {
    format!("{}/", path.trim_end_matches('/'))
}

/// The folder an entry is in and its name.
pub fn entry(path: &str) -> (&str, &str) {
    let path = path.trim_end_matches('/');
    match path.rsplit_once('/') {
        Some((parent, name)) => (folder(parent), name),
        None => ("/", path),
    }
}

/// The first name of `path` and the path in it: `/Pixel/Internal/DCIM` is `Pixel` and `/Internal/DCIM`.
pub fn first(path: &str) -> Option<(&str, &str)> {
    let path = path.trim_matches('/');
    if path.is_empty() {
        return None;
    }
    Some(match path.find('/') {
        Some(at) => (&path[..at], &path[at..]),
        None => (path, "/"),
    })
}

/// `parent/name`.
pub fn join(parent: &str, name: &str) -> String {
    format!("{}/{name}", parent.trim_end_matches('/'))
}

/// A phone's own name for something as an entry of a panel: a slash would be a folder more, `..` the
/// way up, no name nothing to point at (`unnamed` then).
fn shown(name: &str, unnamed: &str) -> String {
    let name: String = (name.trim().chars())
        .map(|one| {
            if one == '/' || one.is_control() {
                '_'
            } else {
                one
            }
        })
        .collect();
    match name.as_str() {
        "" | "." | ".." => unnamed.to_string(),
        _ => name,
    }
}

/// `name` as shown, with a number when one of `taken` has it already.
pub fn free(name: &str, taken: &HashSet<String>, unnamed: &str) -> String {
    let name = shown(name, unnamed);
    let numbered = (2..).map(|number| format!("{name} ({number})"));
    std::iter::once(name.clone())
        .chain(numbered)
        .find(|name| !taken.contains(name))
        .unwrap_or(name)
}

/// The names to show for `names`, each one's own: an equal one later gets a number.
pub fn unique<'a>(names: impl Iterator<Item = &'a str>, unnamed: &str) -> Vec<String> {
    let mut taken = HashSet::new();
    names
        .map(|name| {
            let free = free(name, &taken, unnamed);
            taken.insert(free.clone());
            free
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_taken_apart() {
        assert_eq!(first("/"), None);
        assert_eq!(first(""), None);
        assert_eq!(first("/Pixel"), Some(("Pixel", "/")));
        assert_eq!(first("/Pixel/"), Some(("Pixel", "/")));
        assert_eq!(
            first("/Pixel/SD card/DCIM"),
            Some(("Pixel", "/SD card/DCIM"))
        );
        assert_eq!(entry("/SD card/DCIM/a.jpg"), ("/SD card/DCIM", "a.jpg"));
        assert_eq!(entry("/SD card/"), ("/", "SD card"));
        assert_eq!(folder("/SD card//"), "/SD card");
        assert_eq!(folder(""), "/");
        assert_eq!(join("/", "a"), "/a");
        assert_eq!(join("/a", "b"), "/a/b");
    }

    #[test]
    fn each_shown_name_is_its_own() {
        let names = ["Pixel", "a/b", "Pixel", "", "..", "Pixel (2)", " x\n"];
        let shown = unique(names.into_iter(), "Phone");
        assert_eq!(
            shown,
            [
                "Pixel",
                "a_b",
                "Pixel (2)",
                "Phone",
                "Phone (2)",
                "Pixel (2) (2)",
                "x"
            ]
        );
    }
}
