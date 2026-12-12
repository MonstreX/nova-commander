//! far2l's location menu in the drive menu's place where the system has no drives but mount points
//! (`platform::volumes::LOCATION_MENU`, Linux: far2l's `Mounts::Enum`): the other panel's folder (`-`),
//! home (`~`), the root (`/`), the mounts, the `favorites` file's lines; each entered at its path.
//! Elsewhere FAR's drives.

use crate::platform::files::AsText as _;
use std::path::{Path, PathBuf};

use crate::app::App;
use crate::platform;
use crate::vfs::local::{self, Drive, DriveColumns, MountColumns};

/// What the menu is read with: FAR's columns, far2l's mounts (none with Ctrl+6 off: else its exceptions
/// and columns, F9) and its `favorites` file.
#[derive(Debug, Clone)]
pub(in crate::app) struct Reading {
    columns: DriveColumns,
    mounts: Option<MountColumns>,
    favorites: Option<PathBuf>,
}

impl App {
    /// The menu's reading as the settings are now.
    pub(in crate::app) fn drive_reading(&self) -> Reading {
        Reading {
            columns: self.config.drive_columns,
            mounts: (self.config.location_menu.show_mounts).then(|| {
                let options = &self.config.location_menu;
                MountColumns {
                    exceptions: options.exceptions.clone(),
                    column2: options.column2.clone(),
                    column3: options.column3.clone(),
                }
            }),
            favorites: self.config.favorites_file.clone(),
        }
    }

    /// far2l's `favorites` file of the location menu, beside the settings.
    pub(crate) fn set_favorites_file(&mut self, file: PathBuf) {
        self.config.favorites_file = Some(file);
    }
}

/// The menu's places and the line to select: the panel's drive (FAR), or the place whose path holds
/// the panel's folder most closely (the other panel's folder aside).
pub(in crate::app) fn read(
    reading: &Reading,
    path: Option<PathBuf>,
    other: Option<PathBuf>,
) -> (Vec<Drive>, usize) {
    let drives = list(reading, other);
    let path = path.unwrap_or_default();
    let selected = if platform::volumes::LOCATION_MENU {
        closest(&drives, &path)
    } else {
        let shown = path.text().into_owned();
        let drive =
            |drive: &Drive| starts_with_ignoring_case(&shown, drive.root.trim_end_matches('\\'));
        drives.iter().position(drive)
    };
    (drives, selected.unwrap_or(0))
}

/// The menu's places: far2l's locations (the mounts unless Ctrl+6 hid them, the favourites), or FAR's
/// drives.
pub(in crate::app) fn list(reading: &Reading, other: Option<PathBuf>) -> Vec<Drive> {
    if platform::volumes::LOCATION_MENU {
        let other = other.map(|other| other.text().into_owned());
        local::list_locations(other, reading.mounts.as_ref(), reading.favorites.as_deref())
    } else {
        local::list_drives(&reading.columns)
    }
}

/// The place with the longest path the folder `path` is in; the other panel's folder is not looked at.
fn closest(drives: &[Drive], path: &Path) -> Option<usize> {
    let other = |drive: &Drive| drive.location.as_ref().and_then(|place| place.hotkey) == Some('-');
    (drives.iter().enumerate())
        .filter(|(_, drive)| !other(drive) && path.starts_with(&drive.root))
        .max_by_key(|(_, drive)| drive.root.len())
        .map(|(at, _)| at)
}

/// A place by its hot key (`-`, `~`, `/`).
pub(in crate::app) fn by_hotkey(drives: &[Drive], key: char) -> Option<&Drive> {
    drives
        .iter()
        .find(|drive| drive.location.as_ref().and_then(|place| place.hotkey) == Some(key))
}

fn starts_with_ignoring_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vfs::local::Location;

    fn place(root: &str, hotkey: Option<char>) -> Drive {
        Drive {
            root: root.to_string(),
            letter: None,
            kind: platform::volumes::DriveKind::Fixed,
            disconnected: false,
            subst: None,
            image: None,
            drive_type: None,
            label: None,
            file_system: None,
            size: None,
            associated_path: None,
            volume_read: false,
            location: Some(Location {
                hotkey,
                note: None,
                device: String::new(),
                state: ' ',
                written: None,
                columns: None,
                available: None,
            }),
        }
    }

    #[test]
    fn the_closest_place_holding_the_folder_is_selected_but_the_other_panels() {
        let places = [
            place("/home/me/work", Some('-')),
            place("/home/me", Some('~')),
            place("/", Some('/')),
            place("/media/disk", None),
        ];
        assert_eq!(closest(&places, Path::new("/home/me/work/x")), Some(1));
        assert_eq!(closest(&places, Path::new("/media/disk/a")), Some(3));
        assert_eq!(closest(&places, Path::new("/etc")), Some(2));
        assert_eq!(closest(&places, Path::new("/media/diskette")), Some(2));
    }

    #[test]
    fn a_place_is_chosen_by_its_hot_key() {
        let places = [place("/a", Some('-')), place("/home", Some('~'))];
        assert_eq!(
            by_hotkey(&places, '~').map(|drive| drive.root.as_str()),
            Some("/home")
        );
        assert!(by_hotkey(&places, 'x').is_none());
    }
}
