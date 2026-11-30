//! Ctrl+A's model on Linux, as far2l's dialog reads and sets it (`far2l/src/setattr.cpp`, `fileattr.cpp`,
//! `fileowner.cpp`): a link's times, owner, group and permissions are those of what it leads to (a
//! link's own mean nothing, and `chmod` cannot change them); chattr's immutable and append flags. A
//! change acts on the object opened as root goes along its path (`pinned`: review C3).

use std::fs::{self, Metadata};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rustix::fs::{AtFlags, CWD, IFlags, Mode, OFlags, Timespec, Timestamps, UTIME_OMIT};

use super::accounts::{group_id, group_name, user_id, user_name};
use super::files::{attributes, changed};
use crate::platform::files::{FileProperties, FileTimes, FsFlags, LinkFacts, LinkKind, UnixFacts};

/// The permission bits far2l's dialog edits (`EDITABLE_MODES`).
const EDITABLE: u32 = 0o7777;

pub fn file_properties(path: &Path) -> io::Result<FileProperties> {
    let own = fs::symlink_metadata(path)?;
    let link = own.is_symlink().then(|| LinkFacts {
        kind: LinkKind::Symlink,
        target: fs::read_link(path)
            .map(|target| target.to_string_lossy().into_owned())
            .unwrap_or_default(),
        volume: false,
        known: true,
        editable: true,
    });
    // A broken link has nothing to lead to: its own facts are all there is.
    let shown = match link {
        Some(_) => fs::metadata(path).unwrap_or_else(|_| own.clone()),
        None => own.clone(),
    };
    Ok(FileProperties {
        attributes: attributes(path, &own),
        times: FileTimes {
            created: shown.created().ok(),
            accessed: shown.accessed().ok(),
            modified: shown.modified().ok(),
            changed: changed(&shown),
        },
        owner: user_name(shown.uid()),
        link,
        names: Vec::new(),
        name_count: u32::try_from(shown.nlink()).unwrap_or(u32::MAX),
        unix: Some(unix_facts(path, &shown)),
    })
}

fn unix_facts(path: &Path, metadata: &Metadata) -> UnixFacts {
    UnixFacts {
        mode: metadata.mode() & EDITABLE,
        uid: metadata.uid(),
        gid: metadata.gid(),
        group: group_name(metadata.gid()),
        flags: fs_flags(path).ok().map(|flags| FsFlags {
            immutable: flags.contains(IFlags::IMMUTABLE),
            append: flags.contains(IFlags::APPEND),
        }),
    }
}

/// What the flags are read and set through: a file or a folder only, as e2fsprogs' `fgetflags`: a
/// device is never opened (opening a serial port resets what is on it, a tape rewinds), and what was
/// opened is told again by its own `fstat`.
fn open_for_flags(path: &Path) -> io::Result<OwnedFd> {
    let plain = |metadata: &Metadata| metadata.is_file() || metadata.is_dir();
    let no_flags = || {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "only files and folders have flags",
        )
    };
    let object = super::pinned::object(path)?;
    if !plain(&fs::File::from(object.try_clone()?).metadata()?) {
        return Err(no_flags());
    }
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOCTTY;
    let at = super::pinned::through(&object, path);
    let file = fs::File::from(rustix::fs::open(&at, flags, Mode::empty())?);
    if !plain(&file.metadata()?) {
        return Err(no_flags());
    }
    Ok(OwnedFd::from(file))
}

fn fs_flags(path: &Path) -> io::Result<IFlags> {
    Ok(rustix::fs::ioctl_getflags(open_for_flags(path)?)?)
}

/// Sets or clears one of chattr's flags (far2l's `FSFileFlags::Apply`); nothing when it is so already.
fn set_flag(path: &Path, flag: IFlags, on: bool) -> io::Result<()> {
    let file = open_for_flags(path)?;
    let flags = rustix::fs::ioctl_getflags(&file)?;
    if flags.contains(flag) == on {
        return Ok(());
    }
    let new = if on { flags | flag } else { flags - flag };
    Ok(rustix::fs::ioctl_setflags(&file, new)?)
}

pub fn set_immutable(path: &Path, on: bool) -> io::Result<()> {
    set_flag(path, IFlags::IMMUTABLE, on)
}

pub fn set_append(path: &Path, on: bool) -> io::Result<()> {
    set_flag(path, IFlags::APPEND, on)
}

/// `chmod` of what `path` leads to (far2l's `ESetFileMode`).
pub fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    let object = super::pinned::object(path)?;
    fs::set_permissions(
        super::pinned::through(&object, path),
        fs::Permissions::from_mode(mode & EDITABLE),
    )
}

fn not_found(what: &str, name: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("no {what} \"{name}\""))
}

/// `chown` of what `path` leads to, to the user `name` (far2l's `SetOwner`; a number for one without a
/// name).
pub fn set_owner(path: &Path, name: &str) -> io::Result<()> {
    let uid = user_id(name).ok_or_else(|| not_found("user", name))?;
    let object = super::pinned::object(path)?;
    Ok(rustix::fs::chown(
        super::pinned::through(&object, path),
        Some(rustix::fs::Uid::from_raw(uid)),
        None,
    )?)
}

/// `chown` of what `path` leads to, to the group `name` (far2l's `SetGroup`).
pub fn set_group(path: &Path, name: &str) -> io::Result<()> {
    let gid = group_id(name).ok_or_else(|| not_found("group", name))?;
    let object = super::pinned::object(path)?;
    Ok(rustix::fs::chown(
        super::pinned::through(&object, path),
        None,
        Some(rustix::fs::Gid::from_raw(gid)),
    )?)
}

/// The access and modification times of what `path` leads to (far2l's `ESetFileTime`); a time not
/// given is left. Unix keeps no creation time to set, and its change time is the system's own.
pub fn set_file_times(path: &Path, times: &FileTimes) -> io::Result<()> {
    if times.accessed.is_none() && times.modified.is_none() {
        return Ok(());
    }
    let stamps = Timestamps {
        last_access: timespec(times.accessed),
        last_modification: timespec(times.modified),
    };
    let object = super::pinned::object(path)?;
    let at = super::pinned::through(&object, path);
    Ok(rustix::fs::utimensat(CWD, &at, &stamps, AtFlags::empty())?)
}

/// A time for `utimensat`; none leaves the file's own.
fn timespec(time: Option<SystemTime>) -> Timespec {
    let omit = Timespec {
        tv_sec: 0,
        tv_nsec: UTIME_OMIT,
    };
    let Some(time) = time else {
        return omit;
    };
    let (seconds, nanos) = match time.duration_since(UNIX_EPOCH) {
        Ok(after) => (
            i64::try_from(after.as_secs()),
            i64::from(after.subsec_nanos()),
        ),
        Err(before) => {
            let before = before.duration();
            let whole = i64::try_from(before.as_secs()).map(|secs| -secs);
            match before.subsec_nanos() {
                0 => (whole, 0),
                nanos => (whole.map(|secs| secs - 1), 1_000_000_000 - i64::from(nanos)),
            }
        }
    };
    seconds.map_or(omit, |tv_sec| Timespec {
        tv_sec,
        tv_nsec: nanos,
    })
}

pub use super::accounts::accounts;

/// What `file` says the object is (far2l's `BriefInfo`): "ASCII text", "directory"...; `None` when it
/// says nothing (no `file` installed).
pub fn file_description(path: &Path) -> Option<String> {
    let output = std::process::Command::new("file")
        .args(["-b", "--"])
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next()?.trim();
    (output.status.success() && !line.is_empty()).then(|| line.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_file_is_read_with_its_mode_owner_group_and_times() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a");
        fs::write(&file, b"x").unwrap();
        set_mode(&file, 0o4751).unwrap();
        let properties = file_properties(&file).unwrap();
        let unix = properties.unix.clone().unwrap();
        assert_eq!(unix.mode, 0o4751);
        let own = fs::metadata(&file).unwrap();
        assert_eq!((unix.uid, unix.gid), (own.uid(), own.gid()));
        assert_eq!(properties.owner, user_name(own.uid()));
        assert_eq!(unix.group, group_name(own.gid()));
        assert!(properties.times.modified.is_some() && properties.times.changed.is_some());
        assert_eq!(properties.name_count, 1);
        assert!(properties.link.is_none());
    }

    #[test]
    fn a_link_shows_what_it_leads_to_and_its_target_can_be_changed() {
        let temp = tempfile::tempdir().unwrap();
        let (file, other) = (temp.path().join("file"), temp.path().join("other"));
        fs::write(&file, b"x").unwrap();
        fs::write(&other, b"y").unwrap();
        set_mode(&file, 0o640).unwrap();
        let link = temp.path().join("link");
        std::os::unix::fs::symlink("file", &link).unwrap();
        let properties = file_properties(&link).unwrap();
        assert_eq!(properties.unix.unwrap().mode, 0o640, "the target's");
        assert!(properties.attributes.is_link());
        let facts = properties.link.unwrap();
        assert_eq!((facts.target.as_str(), facts.editable), ("file", true));

        super::super::pinned::modify_link(&link, "other").unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), Path::new("other"));
        assert_eq!(
            fs::read_dir(temp.path()).unwrap().count(),
            3,
            "no passing name left"
        );
    }

    #[test]
    fn the_times_given_are_set_and_the_others_left() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a");
        fs::write(&file, b"x").unwrap();
        let accessed = fs::metadata(&file).unwrap().accessed().unwrap();
        let modified = UNIX_EPOCH + Duration::new(1_000_000_000, 250_000_000);
        let times = FileTimes {
            modified: Some(modified),
            ..FileTimes::default()
        };
        set_file_times(&file, &times).unwrap();
        let after = fs::metadata(&file).unwrap();
        assert_eq!(after.modified().unwrap(), modified);
        assert_eq!(after.accessed().unwrap(), accessed);
        let before_1970 = UNIX_EPOCH - Duration::new(10, 250_000_000);
        let times = FileTimes {
            accessed: Some(before_1970),
            ..FileTimes::default()
        };
        set_file_times(&file, &times).unwrap();
        assert_eq!(
            fs::metadata(&file).unwrap().accessed().unwrap(),
            before_1970
        );
    }

    #[test]
    fn owner_and_group_set_to_the_same_are_allowed_and_unknown_names_are_not() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a");
        fs::write(&file, b"x").unwrap();
        let properties = file_properties(&file).unwrap();
        let unix = properties.unix.unwrap();
        let group = unix.group.unwrap_or(unix.gid.to_string());
        set_group(&file, &group).unwrap();
        let owner = properties.owner.unwrap_or(unix.uid.to_string());
        set_owner(&file, &owner).unwrap();
        let error = set_owner(&file, "no such user, surely").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn chattr_flags_are_read_where_the_file_system_keeps_them() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a");
        fs::write(&file, b"x").unwrap();
        // tmpfs keeps none; ext4 keeps them, and only root may set them: reading is what is checked.
        if let Some(flags) = file_properties(&file).unwrap().unix.unwrap().flags {
            assert_eq!(flags, FsFlags::default());
            set_append(&file, false).unwrap();
        }
    }

    /// Review of the Linux implementation C13: a FIFO (a device alike) is not opened for its flags: it
    /// has none, and the dialog still reads its mode.
    #[test]
    fn a_fifo_is_not_opened_for_flags() {
        let temp = tempfile::tempdir().unwrap();
        let fifo = temp.path().join("fifo");
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &fifo,
            rustix::fs::FileType::Fifo,
            Mode::from_raw_mode(0o600),
            0,
        )
        .unwrap();
        let unix = file_properties(&fifo).unwrap().unix.unwrap();
        assert_eq!(unix.flags, None);
        assert_eq!(unix.mode, 0o600);
        let error = set_append(&fifo, true).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Unsupported);
    }
}
