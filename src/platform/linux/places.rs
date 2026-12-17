//! The user's special folders as the desktop keeps them (freedesktop's `user-dirs.dirs`, what
//! `xdg-user-dir` reads) and the base folders of the XDG specification. No registry.

use std::path::{Path, PathBuf};

/// The special folders this system has, in the order they are offered.
pub const SPECIAL_FOLDERS: &[&str] = &[
    "home",
    "desktop",
    "documents",
    "downloads",
    "pictures",
    "music",
    "videos",
    "templates",
    "public",
    "appData",
    "localAppData",
];

/// There is no registry to read a path from.
pub const READS_REGISTRY: bool = false;

/// No registry here.
pub fn registry_text(_place: &str) -> Option<String> {
    None
}

/// Where the special folder `name` (of [`SPECIAL_FOLDERS`]) is; none when the desktop names none.
pub fn special_folder(name: &str) -> Option<PathBuf> {
    let home = absolute(std::env::var_os("HOME")?.into())?;
    let base = |variable: &str, default: &str| {
        (std::env::var_os(variable).and_then(|folder| absolute(folder.into())))
            .unwrap_or_else(|| home.join(default))
    };
    let config = base("XDG_CONFIG_HOME", ".config");
    let key = match name {
        "home" => return Some(home),
        "appData" => return Some(config),
        "localAppData" => return Some(base("XDG_DATA_HOME", ".local/share")),
        "desktop" => "XDG_DESKTOP_DIR",
        "documents" => "XDG_DOCUMENTS_DIR",
        "downloads" => "XDG_DOWNLOAD_DIR",
        "pictures" => "XDG_PICTURES_DIR",
        "music" => "XDG_MUSIC_DIR",
        "videos" => "XDG_VIDEOS_DIR",
        "templates" => "XDG_TEMPLATES_DIR",
        "public" => "XDG_PUBLICSHARE_DIR",
        _ => return None,
    };
    let text = std::fs::read_to_string(config.join("user-dirs.dirs")).ok()?;
    user_dir(&text, key, &home)
}

/// The specification: a folder that is not absolute says nothing.
fn absolute(folder: PathBuf) -> Option<PathBuf> {
    folder.is_absolute().then_some(folder)
}

/// The folder a `user-dirs.dirs` gives for `key`: `XDG_X_DIR="$HOME/yyy"` or an absolute path, a
/// backslash before a character that means something; the last line of it is the one that counts.
fn user_dir(text: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let value = (text.lines().rev()).find_map(|line| {
        let (name, value) = line.trim().split_once('=')?;
        (name.trim() == key).then(|| value.trim())
    })?;
    let value = value.strip_prefix('"')?.strip_suffix('"')?;
    let (under_home, rest) = match value.strip_prefix("$HOME") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => (true, rest),
        Some(_) => return None,
        None => (false, value),
    };
    let mut path = String::new();
    let mut letters = rest.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => path.extend(letters.next()),
            other => path.push(other),
        }
    }
    if under_home {
        return Some(home.join(path.trim_matches('/')));
    }
    absolute(PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktops_file_names_the_folders() {
        let text = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Рабочий стол\"\nXDG_MUSIC_DIR=\"/srv/mu\\$ic\"\n\
                    XDG_VIDEOS_DIR=\"videos\"\nXDG_DOWNLOAD_DIR=\"$HOME/\"\n";
        let home = Path::new("/home/me");
        let dir = |key: &str| user_dir(text, key, home);
        assert_eq!(dir("XDG_DESKTOP_DIR"), Some("/home/me/Рабочий стол".into()));
        assert_eq!(dir("XDG_MUSIC_DIR"), Some("/srv/mu$ic".into()));
        assert_eq!(dir("XDG_VIDEOS_DIR"), None, "not absolute");
        assert_eq!(dir("XDG_DOWNLOAD_DIR"), Some("/home/me/".into()));
        assert_eq!(dir("XDG_PICTURES_DIR"), None, "not named");
    }

    #[test]
    fn a_name_not_offered_is_no_folder() {
        assert_eq!(special_folder("windows"), None);
        assert_eq!(registry_text("HKLM\\Key\\Value"), None);
    }
}
