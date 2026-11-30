//! What a copy keeps on Linux besides the contents (ADR-0009 §9, S7.4): access rights as Unix has them
//! (owner, group, mode: the owner and group where the system allows them), the times it can set (access
//! and last write; there is no creation time to give and the status change is the system's), a new
//! folder's mode, links as links.

use std::fs::Permissions;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

use crate::platform::files::{FileTimes, Kept, NewLink, SecurityDescriptor};

/// The owner, the group and the mode of `path` (what it leads to).
pub fn read_security(path: &Path) -> io::Result<SecurityDescriptor> {
    let metadata = std::fs::metadata(path)?;
    Ok(SecurityDescriptor(vec![
        u64::from(metadata.uid()),
        u64::from(metadata.gid()),
        u64::from(metadata.mode() & 0o7777),
    ]))
}

/// Gives `path` the rights of `security` and the times of `times`; each one's failure apart.
pub fn apply_kept(
    path: &Path,
    security: Option<&SecurityDescriptor>,
    times: Option<&FileTimes>,
) -> Kept {
    if security.is_none() && times.is_none() {
        return Kept {
            rights: Ok(()),
            times: Ok(()),
        };
    }
    // As root never through a link put in the copy's place (stage review R7L.14, finding 2).
    let held = match super::pinned::held(path) {
        Ok(held) => held,
        Err(error) => {
            let again = io::Error::new(error.kind(), error.to_string());
            return Kept {
                rights: security.map_or(Ok(()), |_| Err(error)),
                times: times.map_or(Ok(()), |_| Err(again)),
            };
        }
    };
    let path = held.path.as_path();
    let rights = security.map_or(Ok(()), |security| write_security(path, security));
    let times = times.map_or(Ok(()), |times| super::set_file_times(path, times));
    Kept { rights, times }
}

/// The owner and group first (a change of them takes set-user-ID away), then the mode.
fn write_security(path: &Path, security: &SecurityDescriptor) -> io::Result<()> {
    let [uid, gid, mode] = security.0[..] else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "no Unix access rights",
        ));
    };
    let number = |value: u64| u32::try_from(value).unwrap_or(u32::MAX);
    let metadata = std::fs::metadata(path)?;
    if (metadata.uid(), metadata.gid()) != (number(uid), number(gid)) {
        rustix::fs::chown(
            path,
            Some(rustix::fs::Uid::from_raw(number(uid))),
            Some(rustix::fs::Gid::from_raw(number(gid))),
        )?;
    }
    std::fs::set_permissions(path, Permissions::from_mode(number(mode) & 0o7777))
}

/// FAR's "Inherit": what a new object gets in its folder, the mode the user's `umask` leaves.
pub fn reset_security(path: &Path) -> io::Result<()> {
    let held = super::pinned::held(path)?;
    let path = held.path.as_path();
    let folder = std::fs::metadata(path)?.is_dir();
    let full = if folder { 0o777 } else { 0o666 };
    std::fs::set_permissions(path, Permissions::from_mode(full & !umask()))
}

/// The process's `umask` as `/proc` tells it (setting it to read it is not safe with threads).
fn umask() -> u32 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    (status.lines())
        .find_map(|line| line.strip_prefix("Umask:"))
        .and_then(|value| u32::from_str_radix(value.trim(), 8).ok())
        .unwrap_or(0o022)
}

/// A new folder takes its source's mode; its owner may still write into it, or the copy could not
/// fill it.
pub fn copy_folder_attributes(source: &Path, destination: &Path) -> io::Result<()> {
    let mode = std::fs::metadata(source)?.mode() & 0o7777;
    let held = super::pinned::held(destination)?;
    std::fs::set_permissions(&held.path, Permissions::from_mode(mode | 0o700))
}

/// A link copied as a link: the same target, as written; both in their folders as root goes along
/// the paths (review C3).
pub fn copy_link(source: &Path, destination: &Path) -> io::Result<()> {
    let (from, to) = (
        super::pinned::pin(source)?,
        super::pinned::pin(destination)?,
    );
    let target = rustix::fs::readlinkat(&from.dir, &from.name, Vec::new())?;
    Ok(rustix::fs::symlinkat(target.as_c_str(), &to.dir, &to.name)?)
}

/// A hard link, or a symbolic one: Unix has one kind for files and folders (a "junction" is one too).
/// The new name is made in its folder as root goes along the path, a hard link's file found so too.
pub fn make_link(kind: NewLink, target: &Path, link: &Path) -> io::Result<()> {
    let at = super::pinned::pin(link)?;
    match kind {
        NewLink::Hard => {
            let file = super::pinned::pin(target)?;
            Ok(rustix::fs::linkat(
                &file.dir,
                &file.name,
                &at.dir,
                &at.name,
                rustix::fs::AtFlags::empty(),
            )?)
        }
        NewLink::Junction | NewLink::Symbolic | NewLink::SymbolicFile | NewLink::SymbolicFolder => {
            Ok(rustix::fs::symlinkat(target, &at.dir, &at.name)?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().mode() & 0o7777
    }

    #[test]
    fn rights_and_times_go_from_one_file_to_another() {
        let temp = tempfile::tempdir().unwrap();
        let (source, copy) = (temp.path().join("a"), temp.path().join("b"));
        std::fs::write(&source, "").unwrap();
        std::fs::write(&copy, "").unwrap();
        std::fs::set_permissions(&source, Permissions::from_mode(0o604)).unwrap();
        let security = read_security(&source).unwrap();
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_234_567_890);
        let times = FileTimes {
            modified: Some(time),
            accessed: Some(time),
            ..FileTimes::default()
        };
        let kept = apply_kept(&copy, Some(&security), Some(&times));
        assert!(kept.rights.is_ok() && kept.times.is_ok(), "{kept:?}");
        assert_eq!(mode(&copy), 0o604);
        assert_eq!(std::fs::metadata(&copy).unwrap().modified().unwrap(), time);
    }

    #[test]
    fn inherit_gives_what_the_umask_leaves() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("f");
        std::fs::write(&file, "").unwrap();
        std::fs::set_permissions(&file, Permissions::from_mode(0o700)).unwrap();
        reset_security(&file).unwrap();
        assert_eq!(mode(&file), 0o666 & !umask());
    }

    #[test]
    fn a_new_folder_takes_the_mode_its_owner_can_fill() {
        let temp = tempfile::tempdir().unwrap();
        let (source, made) = (temp.path().join("s"), temp.path().join("m"));
        std::fs::create_dir(&source).unwrap();
        std::fs::create_dir(&made).unwrap();
        std::fs::set_permissions(&source, Permissions::from_mode(0o555)).unwrap();
        copy_folder_attributes(&source, &made).unwrap();
        assert_eq!(mode(&made), 0o755);
    }

    #[test]
    fn links_are_copied_and_made_as_links() {
        let temp = tempfile::tempdir().unwrap();
        let (link, copy) = (temp.path().join("l"), temp.path().join("c"));
        make_link(NewLink::SymbolicFolder, Path::new("../somewhere"), &link).unwrap();
        copy_link(&link, &copy).unwrap();
        assert_eq!(
            std::fs::read_link(&copy).unwrap(),
            Path::new("../somewhere")
        );
        let (file, hard) = (temp.path().join("f"), temp.path().join("h"));
        std::fs::write(&file, "x").unwrap();
        make_link(NewLink::Hard, &file, &hard).unwrap();
        assert_eq!(std::fs::metadata(&hard).unwrap().nlink(), 2);
    }
}
