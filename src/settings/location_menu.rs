//! The user's own links in the menu of Alt+F1 / Alt+F2 (every system's: `driveMenu.links`) and
//! far2l's location menu's settings (Linux' Alt+F1 / Alt+F2): its `MountsHotkeys` and what its
//! `ChangeDriveMode` shows of the menu's blocks, the mounts (Ctrl+6) and the bookmarks (Ctrl+8); the
//! plugins' items are the drive menu's own switch (Ctrl+7, `driveMenu.show`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// far2l's `favorites` file (its `~/.config/far2l/favorites`): `favorites` next to the settings file.
pub fn favorites_path(settings_path: &Path) -> Option<PathBuf> {
    Some(settings_path.parent()?.join("favorites"))
}

/// A link of the user's in the drive menu (`app::drive::menu::links`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DriveLink {
    /// Shown in the menu; empty: the target.
    pub name: String,
    /// One character, or none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hotkey: String,
    /// `folder`, `special`, `command`, `registry` or `menu` (`links::LinkKind`); another program's
    /// version's is kept as it is.
    pub kind: String,
    /// The folder with its variables, the special folder's name, the command with its plugin's prefix,
    /// the registry's value.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub target: String,
    /// A line across the menu above it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub separator: bool,
    /// A submenu's own links.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<DriveLink>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocationMenuSettings {
    /// The user's links, in their order.
    #[serde(rename = "driveMenu.links")]
    pub links: Vec<DriveLink>,
    /// A place (`other`, `home` or its path) and its hot key (empty: none); the places not here have
    /// far2l's defaults (`-`, `~`, `/`).
    #[serde(rename = "locationMenu.hotkeys")]
    pub hotkeys: BTreeMap<String, String>,
    /// far2l's `DRIVE_SHOW_MOUNTS`: the system's mounts listed.
    #[serde(rename = "locationMenu.showMounts")]
    pub show_mounts: bool,
    /// far2l's `DRIVE_SHOW_BOOKMARKS`: the folder shortcuts after "Bookmarks".
    #[serde(rename = "locationMenu.showBookmarks")]
    pub show_bookmarks: bool,
    /// far2l's `DriveExceptions`: `;`-separated masks of the mounts the menu leaves out.
    #[serde(rename = "locationMenu.exceptions")]
    pub exceptions: String,
    /// far2l's `DriveColumn2` and `DriveColumn3`: a mount's second and third columns (`$U` used, `$T`
    /// total, `$S` state, `$D` device, ...; `$<` and `$>` align the word beside them).
    #[serde(rename = "locationMenu.column2")]
    pub column2: String,
    #[serde(rename = "locationMenu.column3")]
    pub column3: String,
}

/// far2l's `DriveExceptions` default.
pub const DEFAULT_EXCEPTIONS: &str = "/System*;/proc;/proc/*;/sys;/sys/*;/dev;/dev/*;/run;/run/*;/tmp;\
/snap;/snap/*;/private;/private/*;/var/lib/lxcfs;/var/snap/*;/var/spool/cron;/tmp/.*";
/// far2l's `DriveColumn2` default: used and total, the slashes in a line.
pub const DEFAULT_COLUMN2: &str = "$U$</$>$T";
/// far2l's `DriveColumn3` default: the state and the device.
pub const DEFAULT_COLUMN3: &str = "$S$D";

/// far2l's `DriveMenuMode2` default (-1): every block shown.
impl Default for LocationMenuSettings {
    fn default() -> Self {
        Self {
            links: Vec::new(),
            hotkeys: BTreeMap::new(),
            show_mounts: true,
            show_bookmarks: true,
            exceptions: DEFAULT_EXCEPTIONS.to_string(),
            column2: DEFAULT_COLUMN2.to_string(),
            column3: DEFAULT_COLUMN3.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::settings::Settings;

    #[test]
    fn the_location_menu_shows_every_block_until_told_otherwise() {
        let read: Settings = serde_json::from_str(r#"{"locationMenu.showMounts": false}"#).unwrap();
        assert!(!read.location_menu.show_mounts);
        assert!(read.location_menu.show_bookmarks);
        let written = serde_json::to_value(&read).unwrap();
        assert_eq!(written["locationMenu.showBookmarks"], true);
        assert!(written["locationMenu.hotkeys"].is_object());
        assert_eq!(written["locationMenu.column2"], "$U$</$>$T");
        assert_eq!(written["locationMenu.column3"], "$S$D");
        let exceptions = read.location_menu.exceptions;
        assert!(exceptions.starts_with("/System*;/proc;") && exceptions.ends_with(";/tmp/.*"));
        assert!(!exceptions.contains(' ') && !exceptions.contains('\\'));
    }

    #[test]
    fn the_users_links_are_kept_whole_a_later_versions_kind_too() {
        let text = r#"{"driveMenu.links": [
            {"name": "Work", "kind": "menu", "separator": true,
             "links": [{"name": "", "hotkey": "d", "kind": "folder", "target": "%TEMP%"}]},
            {"name": "New", "kind": "cloud", "target": "x"}]}"#;
        let read: Settings = serde_json::from_str(text).unwrap();
        let links = &read.location_menu.links;
        assert!(links[0].separator && links[0].links[0].target == "%TEMP%");
        let written = serde_json::to_value(&read).unwrap();
        let given: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(written["driveMenu.links"], given["driveMenu.links"]);
        let none = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(none["driveMenu.links"], serde_json::json!([]));
    }
}
