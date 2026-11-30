//! The drives FAR's drive menu lists (`far/diskmenu.cpp`, `ChangeDiskMenu`): every letter in use and
//! every remembered network drive, then, on request, the volumes with no letter. What is asked of each
//! drive follows the menu's columns, so a hidden column costs no disk access.

use crate::platform;
use crate::platform::volumes::{CdType, DriveKind, VolumeRoot};

/// What the drive menu shows (FAR's `DRIVE_SHOW_*` bits of `DriveMenuMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriveColumns {
    /// Ctrl+1.
    pub kind: bool,
    /// Ctrl+2: the share of a network drive, the folder of a SUBST drive.
    pub associated_path: bool,
    /// Ctrl+3: the label, and with `shell_name` the name the shell shows.
    pub label: bool,
    pub shell_name: bool,
    /// Ctrl+4.
    pub file_system: bool,
    /// Ctrl+5: the total and free sizes, in megabytes or (`size_float`) as "1.50 G".
    pub size: bool,
    pub size_float: bool,
    /// Ctrl+6 / Ctrl+8 / Ctrl+9: read the label, file system and size of these drives too.
    pub removable: bool,
    pub cd: bool,
    pub network: bool,
    /// Ctrl+7: the plugins' items under the drives; by their hotkeys or (default) by name.
    pub plugins: bool,
    pub sort_plugins_by_hotkey: bool,
    /// "Detect virtual disks": with the type or path column, an attached VHD or VHDX is named "virtual"
    /// (a mounted ISO is named as any CD drive) and the image file is the associated path of both (FAR's
    /// `DRIVE_SHOW_VIRTUAL`).
    pub virtual_disks: bool,
    /// Ctrl+H: the volumes with no letter.
    pub unmounted: bool,
}

impl Default for DriveColumns {
    /// FAR's default `DRIVE_SHOW_TYPE | DRIVE_SHOW_PLUGINS | DRIVE_SHOW_SIZE_FLOAT | DRIVE_SHOW_CDROM`,
    /// and the label (`DRIVE_SHOW_LABEL`, owner 2026-11-09: FAR leaves it off).
    fn default() -> Self {
        Self {
            kind: true,
            associated_path: false,
            label: true,
            shell_name: false,
            file_system: false,
            size: false,
            size_float: true,
            removable: false,
            cd: true,
            network: false,
            plugins: true,
            sort_plugins_by_hotkey: false,
            virtual_disks: false,
            unmounted: false,
        }
    }
}

impl DriveColumns {
    pub fn shows_size(&self) -> bool {
        self.size || self.size_float
    }
}

/// The type column's text, as FAR names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveType {
    Removable,
    Fixed,
    Network,
    /// A remembered network drive that is not connected.
    Disconnected,
    /// An optical drive: what it can do with "Show CD drive parameters" on, else CD-ROM.
    Cd(CdType),
    RamDisk,
    Subst,
    /// A VHD or VHDX image attached as a disk.
    Virtual,
}

/// One line of the drive menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    /// `C:\`, or `\\?\Volume{...}\` for a volume with no letter.
    pub root: String,
    pub letter: Option<char>,
    pub kind: DriveKind,
    /// A remembered network drive that is not connected now.
    pub disconnected: bool,
    /// The folder a SUBST drive stands for, when the type or path column asked for it.
    pub subst: Option<String>,
    /// The image file of a virtual disk, when "Detect virtual disks" and the type or path column asked
    /// for it.
    pub image: Option<String>,
    pub drive_type: Option<DriveType>,
    /// `None`: not shown or not readable (FAR's "not available" when the label was asked for).
    pub label: Option<String>,
    pub file_system: Option<String>,
    /// Total and free bytes.
    pub size: Option<(u64, u64)>,
    /// The share or the SUBST folder (Ctrl+2).
    pub associated_path: Option<String>,
    /// The label, file system and size were looked for (FAR's `ShowDiskInfo`): a label missing then
    /// is "not available".
    pub volume_read: bool,
    /// A place of far2l's location menu (Linux), shown as far2l shows it.
    pub location: Option<Location>,
}

/// What far2l's location menu shows of a place besides its path (`Mounts::Enum`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    /// far2l's default hot keys: `-` the other panel's folder, `~` home, `/` the root.
    pub hotkey: Option<char>,
    /// The third column of a place that is no mount: "Other panel", "Home", "Root".
    pub note: Option<&'static str>,
    /// A mount's device (`$D`).
    pub device: String,
    /// A mount's state (`$S`): ` `, `!` read only, `?` no answer.
    pub state: char,
    /// A line of far2l's `favorites` file: its second and third columns as written.
    pub written: Option<(String, String)>,
    /// A mount's second and third columns to expand (far2l's `DriveColumn2`, `DriveColumn3`).
    pub columns: Option<(String, String)>,
    /// A mount's room free for the user (`$A`).
    pub available: Option<u64>,
}

/// What far2l's location menu shows of the mounts: the masks it leaves out and their two columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountColumns {
    pub exceptions: String,
    pub column2: String,
    pub column3: String,
}

impl Drive {
    /// A separator line of far2l's `favorites` file (`-` for its path), the third column its title.
    pub fn is_separator(&self) -> bool {
        self.root == "-" && (self.location.as_ref()).is_some_and(|place| place.written.is_some())
    }
}

/// far2l's location menu (`Mounts::Enum`): the other panel's folder, home, the root (when no mount
/// nor favourite is), then the mounts, the root's with `/`, then the lines of the `favorites` file
/// (`platform::volumes::favorite_lines`, `location_rules`); without `mounts` (far2l's `DRIVE_SHOW_MOUNTS` off) none is
/// read.
pub fn list_locations(
    other: Option<String>,
    mounts: Option<&MountColumns>,
    favorites: Option<&std::path::Path>,
) -> Vec<Drive> {
    let home = std::env::var("HOME").ok().filter(|home| !home.is_empty());
    let read = mounts.map_or_else(Vec::new, super::location_rules::mounts);
    let columns = mounts.map(|shown| (shown.column2.clone(), shown.column3.clone()));
    let favorites = super::location_rules::favorites(favorites);
    let mut places = locations_of(other, home, (read, columns), &favorites);
    places.extend(favorites.into_iter().map(favorite_place));
    places
}

/// A line of the `favorites` file as a place: the root's key for `/`, no device nor room.
fn favorite_place(favorite: platform::volumes::FavoritePlace) -> Drive {
    let location = Location {
        hotkey: (favorite.path == "/").then_some('/'),
        note: None,
        device: String::new(),
        state: ' ',
        written: Some((favorite.column2, favorite.column3)),
        columns: None,
        available: None,
    };
    location_drive(favorite.path, None, location)
}

fn locations_of(
    other: Option<String>,
    home: Option<String>,
    (mounts, columns): (Vec<platform::volumes::MountPoint>, Option<(String, String)>),
    favorites: &[platform::volumes::FavoritePlace],
) -> Vec<Drive> {
    let place = |path: String, hotkey: char, note: &'static str| {
        location_drive(
            path,
            None,
            Location {
                hotkey: Some(hotkey),
                note: Some(note),
                device: String::new(),
                state: ' ',
                written: None,
                columns: None,
                available: None,
            },
        )
    };
    let mut places = Vec::new();
    places.extend(other.map(|other| place(other, '-', "Other panel")));
    places.extend(home.map(|home| place(home, '~', "Home")));
    let rooted = (mounts.iter().map(|mount| &mount.path))
        .chain(favorites.iter().map(|favorite| &favorite.path))
        .any(|path| path == "/");
    if !rooted {
        places.push(place("/".to_string(), '/', "Root"));
    }
    for mount in mounts {
        let state = match mount.space {
            None => '?',
            Some(space) if space.read_only => '!',
            Some(_) => ' ',
        };
        let size = mount.space.map(|space| (space.total, space.free));
        let location = Location {
            hotkey: (mount.path == "/").then_some('/'),
            note: None,
            device: mount.device,
            state,
            written: None,
            columns: columns.clone(),
            available: mount.space.map(|space| space.available),
        };
        let mut drive = location_drive(mount.path, size, location);
        drive.file_system = Some(mount.file_system);
        places.push(drive);
    }
    places
}

fn location_drive(path: String, size: Option<(u64, u64)>, location: Location) -> Drive {
    Drive {
        root: path,
        letter: None,
        kind: DriveKind::Fixed,
        disconnected: false,
        subst: None,
        image: None,
        drive_type: None,
        label: None,
        file_system: None,
        size,
        associated_path: None,
        volume_read: false,
        location: Some(location),
    }
}

/// The drives in FAR's order: letters A to Z, then the volumes with no letter.
pub fn list_drives(columns: &DriveColumns) -> Vec<Drive> {
    let mut drives: Vec<Drive> = platform::volumes::volume_roots()
        .into_iter()
        .map(|root| describe(root, columns))
        .collect();
    if columns.unmounted {
        drives.extend(
            platform::volumes::unmounted_volumes()
                .into_iter()
                .map(|path| {
                    let root = VolumeRoot {
                        path,
                        letter: None,
                        remembered: false,
                    };
                    describe(root, columns)
                }),
        );
    }
    drives
}

/// A drive as FAR names it in its messages: `C:` for a drive's root, the root itself otherwise.
pub fn drive_name(root: &str) -> String {
    let path = std::path::Path::new(root);
    match platform::files::paths::volume_letter(path) {
        Some(letter) if platform::files::paths::is_root(path) => format!("{letter}:"),
        _ => root.to_string(),
    }
}

/// FAR's `process_location`.
fn describe(volume: VolumeRoot, columns: &DriveColumns) -> Drive {
    let VolumeRoot {
        path: root,
        letter,
        remembered,
    } = volume;
    let mut kind = platform::volumes::drive_kind(&root);
    let disconnected = kind == DriveKind::NoRoot && remembered && letter.is_some();
    if disconnected {
        kind = DriveKind::Remote;
    }
    let wants_kind = columns.kind || columns.associated_path;
    let subst = wants_kind
        .then(|| platform::volumes::subst_target(&root))
        .flatten();
    // FAR's order: a SUBST drive is not looked at as an image.
    let image = (wants_kind && columns.virtual_disks && subst.is_none() && can_be_virtual(kind))
        .then(|| platform::volumes::virtual_disk_file(&root))
        .flatten();
    // FAR's `get_cdrom_type`, with the type column and Ctrl+8.
    let cd = (columns.kind && columns.cd && kind == DriveKind::CdRom)
        .then(|| platform::volumes::cd_type(&root));
    let found = Found {
        disconnected,
        subst: subst.is_some(),
        image: image.is_some(),
        cd,
    };
    let mut drive = Drive {
        drive_type: columns.kind.then(|| drive_type(kind, found)).flatten(),
        associated_path: (subst.clone())
            .or_else(|| image.clone())
            .filter(|_| columns.associated_path),
        root,
        letter,
        kind,
        disconnected,
        subst,
        image,
        label: None,
        file_system: None,
        size: None,
        volume_read: reads_volume(kind, columns),
        location: None,
    };
    if drive.volume_read {
        read_volume(&mut drive, columns);
    }
    // A SUBST of a share is "remote" too; its folder is already there.
    if columns.associated_path && kind == DriveKind::Remote && drive.subst.is_none() {
        drive.associated_path = platform::volumes::network_name(&drive.root);
    }
    drive
}

/// A drive kind an image can be attached as (FAR's `DriveCanBeVirtual`: VHD on a fixed drive, ISO on
/// a CD drive).
pub fn can_be_virtual(kind: DriveKind) -> bool {
    matches!(kind, DriveKind::Fixed | DriveKind::CdRom)
}

/// What was found about a drive besides its kind.
#[derive(Debug, Clone, Copy, Default)]
struct Found {
    disconnected: bool,
    subst: bool,
    image: bool,
    /// What an optical drive can do, when it was asked.
    cd: Option<CdType>,
}

/// FAR's order: a CD drive is named by what it can do (an ISO too), then SUBST, then virtual, then
/// the kind.
fn drive_type(kind: DriveKind, found: Found) -> Option<DriveType> {
    if kind == DriveKind::CdRom {
        return Some(DriveType::Cd(found.cd.unwrap_or(CdType::CdRom)));
    }
    if found.subst {
        return Some(DriveType::Subst);
    }
    if found.image {
        return Some(DriveType::Virtual);
    }
    match kind {
        DriveKind::Removable => Some(DriveType::Removable),
        DriveKind::Fixed => Some(DriveType::Fixed),
        DriveKind::Remote if found.disconnected => Some(DriveType::Disconnected),
        DriveKind::Remote => Some(DriveType::Network),
        DriveKind::RamDisk => Some(DriveType::RamDisk),
        _ => None,
    }
}

/// FAR's `ShowDiskInfo`: removable, CD and network drives are read only when their column is on.
fn reads_volume(kind: DriveKind, columns: &DriveColumns) -> bool {
    (columns.removable || kind != DriveKind::Removable)
        && (columns.cd || kind != DriveKind::CdRom)
        && (columns.network || kind != DriveKind::Remote)
}

fn read_volume(drive: &mut Drive, columns: &DriveColumns) {
    if columns.label || columns.file_system {
        if columns.label && columns.shell_name {
            drive.label = platform::volumes::shell_name(&drive.root);
        }
        let read_label = columns.label && drive.label.is_none();
        if let Some(facts) = platform::volumes::volume_facts(&drive.root) {
            if read_label {
                drive.label = Some(facts.label);
            }
            if columns.file_system {
                drive.file_system = Some(facts.file_system);
            }
        }
    }
    if columns.shows_size() {
        drive.size = platform::volumes::disk_size(&drive.root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mount(path: &str, read_only: Option<bool>) -> platform::volumes::MountPoint {
        platform::volumes::MountPoint {
            path: path.to_string(),
            device: format!("dev{}", path.len()),
            file_system: "ext4".to_string(),
            space: read_only.map(|read_only| platform::volumes::MountSpace {
                total: 100,
                free: 40,
                available: 30,
                read_only,
            }),
        }
    }

    #[test]
    fn far2ls_places_come_first_then_the_mounts() {
        let other = Some("/srv/other".to_string());
        let home = Some("/home/me".to_string());
        let mounts = vec![mount("/data", Some(true)), mount("/net", None)];
        let columns = Some(("$U".to_string(), "$D".to_string()));
        let places = locations_of(other, home, (mounts, columns.clone()), &[]);
        let roots: Vec<&str> = places.iter().map(|place| place.root.as_str()).collect();
        assert_eq!(roots, ["/srv/other", "/home/me", "/", "/data", "/net"]);
        let keys: Vec<Option<char>> = (places.iter())
            .map(|place| place.location.as_ref().and_then(|place| place.hotkey))
            .collect();
        assert_eq!(keys, [Some('-'), Some('~'), Some('/'), None, None]);
        let data = places[3].location.as_ref().unwrap();
        assert_eq!((data.state, data.device.as_str()), ('!', "dev5"));
        assert_eq!(places[3].size, Some((100, 40)));
        assert_eq!(
            (data.available, &data.columns),
            (Some(30), &columns),
            "the mounts' templates"
        );
        assert_eq!(
            places[0].location.as_ref().unwrap().columns,
            None,
            "a place has none"
        );
        assert_eq!(places[4].location.as_ref().unwrap().state, '?');
        assert_eq!(places[2].location.as_ref().unwrap().note, Some("Root"));
    }

    #[test]
    fn a_mounted_root_takes_the_roots_key_in_its_place() {
        let places = locations_of(None, None, (vec![mount("/", Some(false))], None), &[]);
        assert_eq!(places.len(), 1);
        let root = places[0].location.as_ref().unwrap();
        assert_eq!((root.hotkey, root.note, root.state), (Some('/'), None, ' '));
    }

    #[test]
    fn favourites_are_places_and_a_dash_a_separator() {
        let favorite = |path: &str, column3: &str| platform::volumes::FavoritePlace {
            path: path.to_string(),
            column2: "two".to_string(),
            column3: column3.to_string(),
        };
        let favorites = [favorite("-", "Servers"), favorite("/", "")];
        assert!(
            locations_of(None, None, (Vec::new(), None), &favorites).is_empty(),
            "rooted"
        );
        let places: Vec<Drive> = favorites.into_iter().map(favorite_place).collect();
        assert!(places[0].is_separator());
        assert!(!places[1].is_separator());
        let root = places[1].location.as_ref().unwrap();
        assert_eq!(root.hotkey, Some('/'));
        assert_eq!(root.written, Some(("two".to_string(), String::new())));
    }

    #[cfg(windows)]
    fn system_drive() -> char {
        std::env::var("SystemDrive")
            .ok()
            .and_then(|drive| drive.chars().next())
            .unwrap_or('C')
            .to_ascii_uppercase()
    }

    /// Windows' own behaviour (its drives, cmd, names and links): not Linux's.
    #[cfg(windows)]
    #[test]
    fn the_system_drive_is_listed_with_what_the_columns_ask_for() {
        let letter = system_drive();
        let find = |columns: &DriveColumns| {
            // No SCSI commands to a real optical drive from the tests.
            list_drives(&DriveColumns {
                cd: false,
                ..*columns
            })
            .into_iter()
            .find(|drive| drive.letter == Some(letter))
            .unwrap()
        };

        let plain = find(&DriveColumns::default());
        assert_eq!(plain.root, format!("{letter}:\\"));
        assert_eq!(plain.drive_type, Some(DriveType::Fixed));
        assert!(plain.size.is_some());
        assert_eq!(plain.file_system, None, "not asked for");
        assert!(plain.label.is_some(), "the label is shown by default");

        let all = find(&DriveColumns {
            label: true,
            file_system: true,
            associated_path: true,
            ..DriveColumns::default()
        });
        assert!(all.file_system.is_some_and(|fs| !fs.is_empty()));
        assert!(all.label.is_some());
        assert_eq!(all.associated_path, None, "a local disk");

        let detected = find(&DriveColumns {
            virtual_disks: true,
            associated_path: true,
            ..DriveColumns::default()
        });
        assert_eq!(detected.image, None, "a real disk");
        assert_eq!(detected.drive_type, Some(DriveType::Fixed));

        let bare = find(&DriveColumns {
            kind: false,
            size_float: false,
            ..DriveColumns::default()
        });
        assert_eq!((bare.drive_type, bare.size), (None, None));
    }

    #[cfg(windows)]
    #[test]
    fn a_drive_is_named_by_its_letter_and_a_volume_by_its_root() {
        assert_eq!(drive_name("D:\\"), "D:");
        let volume = "\\\\?\\Volume{0}\\";
        assert_eq!(drive_name(volume), volume);
        assert_eq!(drive_name("D:\\folder"), "D:\\folder");
    }

    #[test]
    fn only_asked_for_drive_kinds_are_read() {
        let columns = DriveColumns::default();
        assert!(reads_volume(DriveKind::Fixed, &columns));
        assert!(reads_volume(DriveKind::CdRom, &columns));
        assert!(!reads_volume(DriveKind::Removable, &columns));
        assert!(!reads_volume(DriveKind::Remote, &columns));
        let found = |disconnected, subst, image| Found {
            disconnected,
            subst,
            image,
            cd: None,
        };
        let cases = [
            (
                DriveKind::Remote,
                found(true, false, false),
                Some(DriveType::Disconnected),
            ),
            (
                DriveKind::Fixed,
                found(false, true, false),
                Some(DriveType::Subst),
            ),
            (
                DriveKind::Fixed,
                found(false, false, true),
                Some(DriveType::Virtual),
            ),
            (
                DriveKind::CdRom,
                found(false, false, true),
                Some(DriveType::Cd(CdType::CdRom)),
            ),
            (
                DriveKind::CdRom,
                Found {
                    cd: Some(CdType::BdRe),
                    ..Found::default()
                },
                Some(DriveType::Cd(CdType::BdRe)),
            ),
            (DriveKind::Unknown, Found::default(), None),
        ];
        for (kind, found, expected) in cases {
            assert_eq!(drive_type(kind, found), expected, "{kind:?} {found:?}");
        }
        assert!(can_be_virtual(DriveKind::Fixed) && can_be_virtual(DriveKind::CdRom));
        assert!(!can_be_virtual(DriveKind::Removable) && !can_be_virtual(DriveKind::Remote));
    }
}
