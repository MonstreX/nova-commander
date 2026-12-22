//! Volumes: where they are reached (a volume root: a drive root `C:\` - a letter is one kind of root -,
//! a volume with no letter, a mount point on Unix), what they are, and what FAR's drive menu does to
//! them. Every call takes a root, never a letter.

pub use super::os::{LOCATION_MENU, favorite_lines, mount_points, unmount_line};
pub use super::os::{
    cd_type, cluster_size, connect_network_drive, credentials_refused, detach_virtual_disk,
    device_name, disconnect_network_drive, disk_size, drive_kind, eject_media, free_space,
    has_recycle_bin, hotplug_device, is_ejectable_media, is_persistent_network_drive, load_media,
    network_name, on_local_disk, recycle_bin_capacity, remove_hotplug_device, remove_subst,
    set_volume_label, shell_name, storage_device, subst_target, take_device_changes,
    universal_name, unmounted_volumes, virtual_disk_file, volume_facts, volume_id, volume_of,
    volume_roots,
};

/// The root of the file system `path` is on, found without asking it (a disk that does not answer
/// cannot hold the call): on Linux its mount point by the mounts table, elsewhere the path's own
/// drive or share root.
pub fn mount_root(path: &std::path::Path) -> std::path::PathBuf {
    #[cfg(target_os = "linux")]
    {
        super::os::mount_root(path)
    }
    #[cfg(not(target_os = "linux"))]
    {
        path.ancestors()
            .last()
            .map_or_else(std::path::PathBuf::new, std::path::Path::to_path_buf)
    }
}

/// Whether the files under `path` keep FAT's write times (two-second steps): FAR's "Compare folders"
/// (`filelist.cpp`, `use_fat_time`) asks the file system of the path's root for "FAT" in its name. On
/// Linux never: far2l's `CompareDir` asks no disk, only a plugin's flag. The disk is asked: off the
/// screen's thread.
pub fn fat_write_times(path: &std::path::Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        let _ = path;
        false
    }
    #[cfg(not(target_os = "linux"))]
    {
        let root = mount_root(path);
        volume_facts(&root.to_string_lossy())
            .is_some_and(|facts| facts.file_system.to_uppercase().contains("FAT"))
    }
}

/// The places Find's "In all non-removable drives" (`network`) or "In all local drives" searches, and
/// the folders under them it leaves out: on Linux `/` as far2l, less the pseudo file systems (and the
/// network's without `network`); elsewhere FAR's fixed drives and RAM disks, with or without the
/// network's, those with a letter and those without.
pub fn search_roots(network: bool) -> (Vec<std::path::PathBuf>, Vec<std::path::PathBuf>) {
    #[cfg(target_os = "linux")]
    {
        super::os::search_roots(network)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let takes = |root: &String| match drive_kind(root) {
            DriveKind::Fixed | DriveKind::RamDisk => true,
            DriveKind::Remote => network,
            _ => false,
        };
        let lettered = volume_roots().into_iter().map(|root| root.path);
        let roots = (lettered.chain(unmounted_volumes()))
            .filter(takes)
            .map(std::path::PathBuf::from)
            .collect();
        (roots, Vec::new())
    }
}

/// The process's own folder off `path` before it is unmounted (far2l's `FarChDir` in
/// `Mounts::Unmount`): to the root when it is on it (review of the Linux implementation E13).
pub fn leave_mount(path: &str) {
    let root = std::path::Path::new("/");
    if std::env::current_dir().is_ok_and(|dir| dir.starts_with(path)) {
        // Only a better chance for the unmount; nothing to report when it fails.
        let _ = std::env::set_current_dir(root);
    }
}

/// A file system mounted somewhere, as far2l's location menu lists it (`MountInfo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountPoint {
    pub path: String,
    /// What is mounted: `/dev/sda1`, `tmpfs`, `server:/share`.
    pub device: String,
    pub file_system: String,
    /// `None` when the file system did not answer in time (far2l's "bad", shown `?`).
    pub space: Option<MountSpace>,
}

/// A line of far2l's `favorites` file (beside the settings): a place of the location menu after the
/// mounts, its second and third columns as written; `-` for the path is a separator, its title the
/// third.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FavoritePlace {
    pub path: String,
    pub column2: String,
    pub column3: String,
}

/// A mount's room, as `statvfs` tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MountSpace {
    pub total: u64,
    /// Free for anyone, the administrator's reserve too.
    pub free: u64,
    /// Free for the user.
    pub available: u64,
    pub read_only: bool,
}

/// Which volume a path is on, for the per-volume task queue: two paths on one disk are one volume (a
/// SUBST drive and its folder, a network drive and its UNC path, a mount point and its drive letter).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VolumeId {
    /// What the system numbers it by (Windows: the volume serial number; Unix: `st_dev`).
    Number(u64),
    /// Its root, where the system gives no number.
    Root(std::path::PathBuf),
}

/// A place the drive menu lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeRoot {
    /// `C:\`, a mount point on Unix.
    pub path: String,
    /// A drive letter, where the system has them.
    pub letter: Option<char>,
    /// A remembered network connection, connected now or not.
    pub remembered: bool,
}

/// What kind of drive a root is (`GetDriveTypeW`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    Unknown,
    /// Nothing is mounted there (also a remembered network drive that is not connected).
    NoRoot,
    Removable,
    Fixed,
    Remote,
    CdRom,
    RamDisk,
}

/// What an optical drive can do, as FAR names it in the drive menu (`cd_type`, `far/cddrv.hpp`; its
/// CD-R and DVD-R are never chosen by `get_cd_type`, so they are not here).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CdType {
    CdRom,
    CdRw,
    CdRwDvd,
    DvdRom,
    DvdRw,
    DvdRam,
    BdRom,
    BdR,
    BdRe,
    HdDvdRom,
    HdDvdR,
    HdDvdRw,
    HdDvdRam,
}

/// A volume's label, file system and serial number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeFacts {
    pub label: String,
    pub file_system: String,
    /// The number the file system was given when it was made (FAR's "Serial number", `XXXX-XXXX`);
    /// `None` where the system has none.
    pub serial: Option<u32>,
}

/// The device a volume is on, as its driver describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageDevice {
    pub vendor: String,
    pub product: String,
    /// "NVMe", "SATA", "USB", ...; empty when unknown.
    pub bus: String,
}

/// A device that can be removed safely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotplugDevice {
    /// The system's handle of the device (Windows: the device node, `DEVINST`).
    pub(super) node: u32,
    /// What the system calls it ("USB Mass Storage Device").
    pub description: String,
    /// Its own name ("SanDisk Ultra USB Device"); may be empty.
    pub friendly_name: String,
}
