//! The disks a folder is on as far2l's info panel and copy read them (review of the Linux implementation
//! D4 = E4; far2l's `infolist.cpp`, `apiGetVolumeInformation`, `apiGetDiskSize`): the file system's kind
//! by the mounts table (no call reaches it, so a dead NFS cannot hold the menu or the editor), its label
//! by `/dev/disk/by-label`, its number (`f_fsid`), size and room by `statvfs`; the computer, the user and
//! the memory (`uname`, `sysinfo`).

use std::path::{Path, PathBuf};

use crate::platform::system::{Amount, MemoryFacts, NameFormats, SystemFacts};
use crate::platform::volumes::{DriveKind, VolumeFacts};

/// The file systems reached over a network.
const NETWORK: &[&str] = &[
    "nfs",
    "nfs4",
    "cifs",
    "smb3",
    "smbfs",
    "ncpfs",
    "afs",
    "fuse.sshfs",
    "fuse.rclone",
    "davfs",
    "fuse.davfs2",
    "ceph",
    "glusterfs",
    "fuse.glusterfs",
    "lustre",
];
/// The ones in memory.
const MEMORY: &[&str] = &["tmpfs", "ramfs", "devtmpfs"];
/// The optical discs'.
const OPTICAL: &[&str] = &["iso9660", "udf"];

/// The file systems that hold no files of a disk: never searched.
const PSEUDO: &[&str] = &[
    "proc",
    "sysfs",
    "devtmpfs",
    "devpts",
    "cgroup",
    "cgroup2",
    "securityfs",
    "debugfs",
    "tracefs",
    "pstore",
    "bpf",
    "mqueue",
    "hugetlbfs",
    "configfs",
    "fusectl",
    "binfmt_misc",
    "autofs",
    "efivarfs",
    "rpc_pipefs",
    "nsfs",
];

/// Find's "In all non-removable drives" and, without `network`, "In all local drives" (review E3):
/// far2l searches `/` for both; here so too, leaving out the mount points of the system's pseudo file
/// systems (`/proc`, `/sys`, `/dev`) and, without `network`, the network's.
pub fn search_roots(network: bool) -> (Vec<PathBuf>, Vec<PathBuf>) {
    search_roots_in(&super::mounts::mounts_table(), network)
}

fn search_roots_in(table: &str, network: bool) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let left_out = (super::mounts::parse_mounts(table).into_iter())
        .filter(|mount| {
            PSEUDO.contains(&mount.file_system.as_str())
                || (!network
                    && kind_of(&mount.device, &mount.file_system, |_| false) == DriveKind::Remote)
        })
        .map(|mount| PathBuf::from(mount.path))
        .collect();
    (vec![PathBuf::from("/")], left_out)
}

/// The volume `path` is on: its mount point (`mount_root`, by the table alone).
pub fn volume_of(path: &Path) -> PathBuf {
    super::mounts::mount_root(path)
}

/// One line of the mounts table: what is mounted at `root` and its file system (the last mount there).
fn mounted_at(root: &str) -> Option<(String, String)> {
    let mounts = super::mounts::mounts_at(root);
    mounts.last().cloned()
}

/// The kind of the file system mounted at `root` (a volume root, `volume_of`).
pub fn drive_kind(root: &str) -> DriveKind {
    let Some((device, file_system)) = mounted_at(root) else {
        return DriveKind::NoRoot;
    };
    kind_of(&device, &file_system, is_removable)
}

fn kind_of(device: &str, file_system: &str, removable: impl Fn(&str) -> bool) -> DriveKind {
    if NETWORK.contains(&file_system) || file_system.starts_with("nfs") {
        DriveKind::Remote
    } else if MEMORY.contains(&file_system) {
        DriveKind::RamDisk
    } else if OPTICAL.contains(&file_system) {
        DriveKind::CdRom
    } else if device.starts_with("/dev/") && removable(device) {
        DriveKind::Removable
    } else {
        DriveKind::Fixed
    }
}

/// Whether the block device (or the disk a partition is on) says it is removable (`/sys/class/block`).
fn is_removable(device: &str) -> bool {
    let Ok(real) = std::fs::canonicalize(device) else {
        return false;
    };
    let Some(name) = real.file_name() else {
        return false;
    };
    let Ok(node) = std::fs::canonicalize(Path::new("/sys/class/block").join(name)) else {
        return false;
    };
    [Some(node.as_path()), node.parent()]
        .into_iter()
        .flatten()
        .filter_map(|place| std::fs::read_to_string(place.join("removable")).ok())
        .any(|text| text.trim() == "1")
}

/// The label, file system and number of the volume mounted at `root` (far2l's
/// `apiGetVolumeInformation`: `f_fsid` for the number; only its low half has room here).
pub fn volume_facts(root: &str) -> Option<VolumeFacts> {
    let (device, file_system) = mounted_at(root)?;
    let serial = rustix::fs::statvfs(root)
        .ok()
        .map(|stats| u32::try_from(stats.f_fsid & u64::from(u32::MAX)).unwrap_or(0));
    Some(VolumeFacts {
        label: label_of(&device).unwrap_or_default(),
        file_system,
        serial,
    })
}

/// The label udev gives the device (`/dev/disk/by-label`, its `\xHH` escapes read).
fn label_of(device: &str) -> Option<String> {
    let real = std::fs::canonicalize(device).ok()?;
    let labels = std::fs::read_dir("/dev/disk/by-label").ok()?;
    labels.flatten().find_map(|entry| {
        let leads = std::fs::canonicalize(entry.path()).ok()?;
        (leads == real).then(|| udev_unescaped(&entry.file_name().to_string_lossy()))
    })
}

/// udev's `\xHH` escapes (a space is `\x20`) as their bytes.
fn udev_unescaped(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let hex = after
            .strip_prefix(b"x")
            .and_then(|digits| digits.get(..2))
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match (first, hex) {
            (b'\\', Some(byte)) => {
                bytes.push(byte);
                rest = &after[3..];
            }
            _ => {
                bytes.push(first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The size of the file system `path` is on and the room the user may take of it (far2l's
/// `apiGetDiskSize`: `statvfs`).
pub fn disk_size(path: &str) -> Option<(u64, u64)> {
    let stats = rustix::fs::statvfs(path).ok()?;
    let unit = stats.f_frsize.max(1);
    Some((
        stats.f_blocks.saturating_mul(unit),
        stats.f_bavail.saturating_mul(unit),
    ))
}

/// The room the user may take in `dir` (copy's "not enough space" question).
pub fn free_space(dir: &Path) -> Option<u64> {
    let stats = rustix::fs::statvfs(dir).ok()?;
    Some(stats.f_bavail.saturating_mul(stats.f_frsize.max(1)))
}

/// Whether `path` is on a disk of this computer, not over a network (the editor reads its syntax
/// ahead there); by the mounts table alone.
pub fn on_local_disk(path: &Path) -> bool {
    let root = volume_of(path);
    !matches!(
        drive_kind(&root.to_string_lossy()),
        DriveKind::Remote | DriveKind::NoRoot
    )
}

/// The computer, the user and the memory (far2l's info panel: `gethostname`, the user, `sysinfo`).
/// Linux has one name of each kind: the formats asked for change nothing.
pub fn system_facts(_names: NameFormats) -> SystemFacts {
    let uid = rustix::process::getuid().as_raw();
    SystemFacts {
        computer_name: rustix::system::uname()
            .nodename()
            .to_string_lossy()
            .into_owned(),
        user_name: super::accounts::user_name(uid).unwrap_or_else(|| uid.to_string()),
        elevated: rustix::process::geteuid().is_root(),
        memory: Some(memory()),
        ..SystemFacts::default()
    }
}

/// far2l's memory lines: the physical memory, the swap, both together.
fn memory() -> MemoryFacts {
    let info = rustix::system::sysinfo();
    let unit = u64::from(info.mem_unit.max(1));
    // `c_ulong` is `u64` on the 64-bit systems the port builds for.
    let bytes = |count: u64| count.saturating_mul(unit);
    let physical = Amount {
        total: bytes(info.totalram),
        available: bytes(info.freeram),
    };
    let swap = Amount {
        total: bytes(info.totalswap),
        available: bytes(info.freeswap),
    };
    MemoryFacts {
        committable: Amount {
            total: physical.total.saturating_add(swap.total),
            available: physical.available.saturating_add(swap.available),
        },
        addressable: None,
        physical,
        swap: Some(swap),
        installed: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_system_s_kind_is_told_by_its_type() {
        let fixed = |_: &str| false;
        assert_eq!(kind_of("server:/share", "nfs4", fixed), DriveKind::Remote);
        assert_eq!(kind_of("//host/share", "cifs", fixed), DriveKind::Remote);
        assert_eq!(kind_of("tmpfs", "tmpfs", fixed), DriveKind::RamDisk);
        assert_eq!(kind_of("/dev/sr0", "iso9660", fixed), DriveKind::CdRom);
        assert_eq!(kind_of("/dev/sda1", "ext4", fixed), DriveKind::Fixed);
        assert_eq!(kind_of("/dev/sdb1", "vfat", |_| true), DriveKind::Removable);
        assert_eq!(
            kind_of("C:\\", "9p", fixed),
            DriveKind::Fixed,
            "WSL's drives"
        );
    }

    /// Review E3: all drives are `/`, the pseudo file systems left out, the network's too unless asked.
    #[test]
    fn all_drives_are_the_root_less_what_holds_no_disk_s_files() {
        let table = "/dev/sda1 / ext4 rw 0 0\n\
            proc /proc proc rw 0 0\n\
            sysfs /sys sysfs rw 0 0\n\
            udev /dev devtmpfs rw 0 0\n\
            server:/share /mnt/share nfs4 rw 0 0\n\
            /dev/sdb1 /media/usb vfat rw 0 0\n";
        let (roots, left_out) = search_roots_in(table, false);
        assert_eq!(roots, [PathBuf::from("/")]);
        assert_eq!(
            left_out,
            ["/proc", "/sys", "/dev", "/mnt/share"].map(PathBuf::from)
        );
        let (_, left_out) = search_roots_in(table, true);
        assert_eq!(left_out, ["/proc", "/sys", "/dev"].map(PathBuf::from));
    }

    #[test]
    fn udev_s_escapes_are_read() {
        assert_eq!(udev_unescaped("My\\x20Disk"), "My Disk");
        assert_eq!(udev_unescaped("plain"), "plain");
        assert_eq!(udev_unescaped("a\\xZZ"), "a\\xZZ");
    }

    #[test]
    fn the_root_and_the_system_are_described() {
        assert_eq!(volume_of(Path::new("/")), Path::new("/"));
        assert!(volume_facts("/").is_some_and(|facts| !facts.file_system.is_empty()));
        let (total, available) = disk_size("/").unwrap();
        assert!(total > 0 && available <= total);
        assert!(free_space(Path::new("/")).is_some());
        let facts = system_facts(NameFormats::default());
        assert!(!facts.computer_name.is_empty() && !facts.user_name.is_empty());
        let memory = facts.memory.unwrap();
        assert!(memory.physical.total > 0 && memory.physical.available <= memory.physical.total);
    }
}
