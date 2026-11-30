//! The mount points of far2l's location menu (its `MountInfo` for the menu: the behaviour, not the
//! code): the mounts table less the exceptions (far2l's `DriveExceptions`: `/proc`, `/sys`, ...), each
//! one's room asked with `statvfs` on a thread of its own, and one second at most for all (a network
//! file system that does not answer is shown as such, not waited for). A mount whose last asking has
//! not come back is not asked again until it does (review of the Linux implementation B13: each
//! opening of the menu left one more thread on a dead NFS).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::platform::volumes::{MountPoint, MountSpace};

/// far2l's location menu, not FAR's drive menu.
pub const LOCATION_MENU: bool = true;

/// far2l's `DISK_SPACE_QUERY_TIMEOUT_MSEC`.
const SPACE_WAIT: Duration = Duration::from_secs(1);

/// The mounts the location menu lists, in the table's order, with their room where it came in time;
/// `keep` tells which (far2l's exceptions, `vfs::local::drives`: what is left out is never asked).
pub fn mount_points(keep: &dyn Fn(&str) -> bool) -> Vec<MountPoint> {
    let mut mounts = parse_mounts(&mounts_table());
    mounts.retain(|mount| keep(&mount.path));
    let probes: Vec<Arc<Probe>> = mounts.iter().map(|mount| probe(&mount.path)).collect();
    let deadline = Instant::now() + SPACE_WAIT;
    while Instant::now() < deadline && probes.iter().any(|probe| !probe.done()) {
        std::thread::sleep(Duration::from_millis(10));
    }
    for (mount, probe) in mounts.iter_mut().zip(&probes) {
        if probe.done() {
            mount.space = *probe.space.lock().unwrap_or_else(PoisonError::into_inner);
        }
    }
    mounts
}

/// The last asking of each mount's room.
static PROBES: Mutex<Option<HashMap<String, Arc<Probe>>>> = Mutex::new(None);

/// One asking of a mount's room, on a thread of its own.
#[derive(Default)]
struct Probe {
    done: AtomicBool,
    space: Mutex<Option<MountSpace>>,
}

impl Probe {
    fn done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }
}

/// The asking of `path`'s room: the one still out when its file system has not answered it, else a
/// new one. A thread that never comes back (a share gone) is let go: nobody waits for it.
fn probe(path: &str) -> Arc<Probe> {
    let mut probes = PROBES.lock().unwrap_or_else(PoisonError::into_inner);
    let probes = probes.get_or_insert_with(HashMap::new);
    if let Some(out) = probes.get(path).filter(|probe| !probe.done()) {
        return Arc::clone(out);
    }
    let probe = Arc::new(Probe::default());
    let asking = Arc::clone(&probe);
    let place = path.to_string();
    let started = std::thread::Builder::new()
        .name("mount space".to_string())
        .spawn(move || {
            let answer = space(&place);
            *asking.space.lock().unwrap_or_else(PoisonError::into_inner) = answer;
            asking.done.store(true, Ordering::Release);
        });
    if started.is_err() {
        probe.done.store(true, Ordering::Release);
    }
    probes.insert(path.to_string(), Arc::clone(&probe));
    probe
}

/// A place's path as one word of the POSIX shell (`unmount.sh`'s `"$1"`).
fn quoted(path: &str) -> String {
    format!("'{}'", path.replace('\'', r"'\''"))
}

/// far2l's command for unmounting `path` (`unmount.sh`): `umount`, forced by `sudo umount -f`.
pub fn unmount_line(path: &str, force: bool) -> String {
    if force {
        format!("sudo umount -f {}", quoted(path))
    } else {
        format!("umount {}", quoted(path))
    }
}

/// The kernel's mounts table (`/etc/mtab` where `/proc` is not there).
pub(super) fn mounts_table() -> String {
    std::fs::read_to_string("/proc/self/mounts")
        .or_else(|_| std::fs::read_to_string("/etc/mtab"))
        .unwrap_or_default()
}

/// The mounts table as last read, kept for a moment: every reading of a folder asks for its mount
/// (stage review R7L.14, finding 5: the table read and parsed each time is slow with a container's or
/// snap's hundreds of mounts).
static TABLE: Mutex<Option<(Instant, Arc<str>)>> = Mutex::new(None);

/// How long a mounts table read stays the one asked.
const TABLE_KEPT: Duration = Duration::from_secs(1);

fn recent_table() -> Arc<str> {
    let mut kept = TABLE.lock().unwrap_or_else(PoisonError::into_inner);
    match kept.as_ref() {
        Some((read, table)) if read.elapsed() < TABLE_KEPT => Arc::clone(table),
        _ => {
            let table: Arc<str> = mounts_table().into();
            *kept = Some((Instant::now(), Arc::clone(&table)));
            table
        }
    }
}

/// The mount point the path `path` is under, from the mounts table alone (review of the Linux
/// implementation B1: no call reaches the file system, so a dead NFS cannot hold it): the longest one
/// its path begins with, `/` when there is none. Its names are taken as written (a link on the way is
/// not followed: one to a mount is counted under the mount it is on, docs/tech-debt.md).
pub fn mount_root(path: &std::path::Path) -> std::path::PathBuf {
    mount_root_in(&recent_table(), path)
}

/// What is mounted at `root` and its file system, each mount there in the table's order.
pub(super) fn mounts_at(root: &str) -> Vec<(String, String)> {
    (parse_mounts(&mounts_table()).into_iter())
        .filter(|mount| mount.path == root)
        .map(|mount| (mount.device, mount.file_system))
        .collect()
}

fn mount_root_in(table: &str, path: &std::path::Path) -> std::path::PathBuf {
    let mounts = parse_mounts(table);
    (mounts.iter())
        .map(|mount| std::path::Path::new(&mount.path))
        .filter(|mount| path.starts_with(mount))
        .max_by_key(|mount| mount.components().count())
        .map_or_else(
            || std::path::PathBuf::from("/"),
            std::path::Path::to_path_buf,
        )
}

/// The allocation unit of the file system `path` is on (far2l's `GetDiskFreeSpace` of the folder:
/// `statvfs`'s fragment size, the unit its blocks are counted in).
pub fn cluster_size(path: &str) -> Option<u64> {
    let stats = rustix::fs::statvfs(path).ok()?;
    Some(stats.f_frsize).filter(|&size| size > 0)
}

fn space(path: &str) -> Option<MountSpace> {
    let stats = rustix::fs::statvfs(path).ok()?;
    let unit = stats.f_frsize.max(1);
    Some(MountSpace {
        total: stats.f_blocks.saturating_mul(unit),
        free: stats.f_bfree.saturating_mul(unit),
        available: stats.f_bavail.saturating_mul(unit),
        read_only: stats.f_flag.contains(rustix::fs::StatVfsMountFlags::RDONLY),
    })
}

/// The mounts table's lines (`device path type options ...`, `\040` for a space); no room asked yet.
pub(super) fn parse_mounts(table: &str) -> Vec<MountPoint> {
    let mut mounts = Vec::new();
    for line in table.lines() {
        let mut fields = line.split_whitespace().map(unescape);
        let (Some(device), Some(path)) = (fields.next(), fields.next()) else {
            continue;
        };
        if !path.starts_with('/') {
            continue;
        }
        mounts.push(MountPoint {
            path,
            device,
            file_system: fields.next().unwrap_or_default(),
            space: None,
        });
    }
    mounts
}

/// The table's `\ooo` octal escapes (space, tab, newline, backslash).
fn unescape(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let octal = bytes.get(at + 1..at + 4).filter(|digits| {
            bytes[at] == b'\\' && digits.iter().all(|digit| (b'0'..=b'7').contains(digit))
        });
        match octal.and_then(|digits| u8::from_str_radix(std::str::from_utf8(digits).ok()?, 8).ok())
        {
            Some(byte) => {
                out.push(byte);
                at += 4;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_read_with_its_escapes() {
        let table = "/dev/sda1 / ext4 rw 0 0\n\
            proc /proc proc rw 0 0\n\
            /dev/sdb1 /media/my\\040disk vfat rw 0 0\n\
            server:/share /mnt/share nfs4 rw 0 0\n\
            none relative x rw 0 0\n";
        let mounts = parse_mounts(table);
        let paths: Vec<&str> = mounts.iter().map(|mount| mount.path.as_str()).collect();
        assert_eq!(paths, ["/", "/proc", "/media/my disk", "/mnt/share"]);
        assert_eq!(mounts[0].device, "/dev/sda1");
        assert_eq!(mounts[0].file_system, "ext4");
        assert_eq!(mounts[3].device, "server:/share");
    }

    /// Review of the Linux implementation B1: each path's mount point is its own, the longest one
    /// whose names it begins with; a name that only begins alike is not under it.
    #[test]
    fn a_path_s_mount_point_is_the_longest_one_above_it() {
        let table = "/dev/sda1 / ext4 rw 0 0\n\
            server:/share /mnt/share nfs4 rw 0 0\n\
            other:/deep /mnt/share/deep nfs4 rw 0 0\n\
            /dev/sdb1 /media/my\\040disk vfat rw 0 0\n";
        let root = |path: &str| mount_root_in(table, std::path::Path::new(path));
        assert_eq!(root("/home/user/a.txt"), std::path::Path::new("/"));
        assert_eq!(root("/mnt/share/x"), std::path::Path::new("/mnt/share"));
        assert_eq!(root("/mnt/share"), std::path::Path::new("/mnt/share"));
        assert_eq!(
            root("/mnt/share/deep/y"),
            std::path::Path::new("/mnt/share/deep")
        );
        assert_eq!(root("/mnt/shared/z"), std::path::Path::new("/"));
        assert_eq!(
            root("/media/my disk/f"),
            std::path::Path::new("/media/my disk")
        );
        assert_eq!(
            mount_root_in("", std::path::Path::new("/a")),
            std::path::Path::new("/")
        );
    }

    /// Stage review R7L.14, finding 5: the table is read once for the readings of a moment.
    #[test]
    fn the_table_is_read_once_a_moment() {
        let (first, second) = (recent_table(), recent_table());
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(
            mount_root(std::path::Path::new("/")),
            std::path::Path::new("/")
        );
    }

    /// Review B13: a mount whose asking is still out is not asked again; one that answered is.
    #[test]
    fn a_mount_still_asked_is_not_asked_again() {
        let path = "/nc-test-never-mounted";
        let first = probe(path);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !first.done() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(first.done(), "a path that is not there answers at once");
        let again = probe(path);
        assert!(!Arc::ptr_eq(&first, &again), "answered: asked anew");
        let out = Arc::new(Probe::default());
        let place = "/nc-test-hanging".to_string();
        PROBES
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(place.clone(), Arc::clone(&out));
        assert!(Arc::ptr_eq(&probe(&place), &out), "still out: the same one");
    }

    #[test]
    fn the_root_is_mounted_with_its_room() {
        let mounts = mount_points(&|_| true);
        let root = mounts.iter().find(|mount| mount.path == "/");
        if let Some(space) = root.and_then(|root| root.space) {
            assert!(space.total >= space.free && space.free >= space.available);
        }
    }
}
