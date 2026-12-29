//! A file's or a folder's attributes and times set as an archive keeps them (arclite's `File::set_attr_nt`,
//! `set_time_nt` as it extracts): Windows' `SetFileAttributesW`; the times through a handle opened for its
//! attributes only, a folder's too (`FILE_FLAG_BACKUP_SEMANTICS`).

use std::fs::{FileTimes, OpenOptions};
use std::io;
use std::path::Path;
use std::time::SystemTime;

/// The times to set; `None` leaves that one as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SetTimes {
    pub created: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub modified: Option<SystemTime>,
}

/// `path`'s attributes set to `attributes` (Windows' `FILE_ATTRIBUTE_*`; 0 as `FILE_ATTRIBUTE_NORMAL`),
/// through a handle opened as the times' (`FILE_BASIC_INFO`, its times 0: left as they are), so a path
/// past `MAX_PATH` takes them as std opens it.
#[cfg(windows)]
pub fn set_attributes(path: &Path, attributes: u32) -> io::Result<()> {
    set_attributes_of(&open_for_times(path, 0)?, attributes)
}

/// [`set_attributes`] of `path` itself: a link's own, not those of what it leads to.
#[cfg(windows)]
pub(super) fn set_own_attributes(path: &Path, attributes: u32) -> io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
    set_attributes_of(
        &open_for_times(path, FILE_FLAG_OPEN_REPARSE_POINT)?,
        attributes,
    )
}

#[cfg(windows)]
fn set_attributes_of(file: &std::fs::File, attributes: u32) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_NORMAL, FILE_BASIC_INFO, FileBasicInfo, SetFileInformationByHandle,
    };
    let info = FILE_BASIC_INFO {
        CreationTime: 0,
        LastAccessTime: 0,
        LastWriteTime: 0,
        ChangeTime: 0,
        FileAttributes: if attributes == 0 {
            FILE_ATTRIBUTE_NORMAL
        } else {
            attributes
        },
    };
    let size = u32::try_from(size_of::<FILE_BASIC_INFO>()).unwrap_or(0);
    // SAFETY: the file's own handle, open through the call; the structure is a local of `size` bytes.
    let done = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileBasicInfo,
            (&raw const info).cast(),
            size,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// `path`'s read-only bit as `attributes` says (`FILE_ATTRIBUTE_READONLY`): what a Unix file keeps of them.
/// Read-only takes every write bit; not read-only gives the owner's back and no one else's (the
/// standard library's `set_readonly(false)` is `a+w`: every user could write the file).
#[cfg(not(windows))]
pub fn set_attributes(path: &Path, attributes: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path)?.permissions().mode() & 0o7777;
    let mode = if attributes & 1 != 0 {
        mode & !0o222
    } else {
        mode | 0o200
    };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

/// `path`'s Unix permissions as an archive keeps them (arclite's `extract_access_rights`), the way tar
/// extracts for a user (review R1v C3): the permission bits less the `umask`, never set-user-ID,
/// set-group-ID or sticky (an archive's `04755` tool would be the user's own set-user-ID program); root
/// gets the mode's low twelve bits as they are. Windows keeps no mode: nothing is done there.
pub fn set_unix_mode(path: &Path, mode: u32) -> io::Result<()> {
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = match effective_uid() {
            Some(0) => mode & 0o7777,
            _ => mode & 0o777 & !umask(),
        };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }
    #[cfg(windows)]
    {
        let _ = (path, mode);
        Ok(())
    }
}

/// A new file (one there is an error) only its owner may read or write (Unix 0600; Windows' takes its
/// folder's rights): what is written into it does not show to others until [`keep_rights`] gives it its
/// own (an archive's decrypted items, a private archive written anew).
pub fn create_new_private(path: &Path) -> io::Result<std::fs::File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// `to`, about to take `from`'s place, given `from`'s mode, owner and group (the owner and group where
/// the system lets it); when `from` is not there, the mode a new file gets (0666 less the `umask`).
/// Nothing on Windows, where a file's rights come from its folder.
pub fn keep_rights(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let Ok(old) = std::fs::metadata(from) else {
            let mode = 0o666 & !umask();
            return std::fs::set_permissions(to, std::fs::Permissions::from_mode(mode));
        };
        let _ = std::os::unix::fs::chown(to, Some(old.uid()), Some(old.gid()));
        std::fs::set_permissions(to, std::fs::Permissions::from_mode(old.mode() & 0o7777))
    }
    #[cfg(windows)]
    {
        let _ = (from, to);
        Ok(())
    }
}

/// The process's `umask` as Linux's `/proc` tells it (setting it to read it is not safe with threads);
/// the usual 022 where it cannot be read.
#[cfg(not(windows))]
fn umask() -> u32 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    (status.lines())
        .find_map(|line| line.strip_prefix("Umask:"))
        .and_then(|value| u32::from_str_radix(value.trim(), 8).ok())
        .unwrap_or(0o022)
}

/// The process's effective user as Linux's `/proc` tells it (`Uid:` real, effective, ...); none where it
/// cannot be read.
#[cfg(not(windows))]
fn effective_uid() -> Option<u32> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let ids = status.lines().find_map(|line| line.strip_prefix("Uid:"))?;
    ids.split_whitespace().nth(1)?.parse().ok()
}

/// Windows' "Archive" attribute taken off `path`, its others kept (WinSCP's `ClearArchive` of an upload's
/// source).
#[cfg(windows)]
pub fn clear_archive(path: &Path) -> io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_ARCHIVE;
    let attributes = std::fs::metadata(path)?.file_attributes();
    match attributes & FILE_ATTRIBUTE_ARCHIVE {
        0 => Ok(()),
        _ => set_attributes(path, attributes & !FILE_ATTRIBUTE_ARCHIVE),
    }
}

/// No file elsewhere has an "Archive" attribute: nothing to take off.
#[cfg(not(windows))]
pub fn clear_archive(path: &Path) -> io::Result<()> {
    std::fs::metadata(path).map(|_| ())
}

/// `path`'s times (a file's or a folder's) set to those given.
pub fn set_times(path: &Path, times: SetTimes) -> io::Result<()> {
    let mut set = FileTimes::new();
    if let Some(modified) = times.modified {
        set = set.set_modified(modified);
    }
    if let Some(accessed) = times.accessed {
        set = set.set_accessed(accessed);
    }
    #[cfg(windows)]
    if let Some(created) = times.created {
        use std::os::windows::fs::FileTimesExt;
        set = set.set_created(created);
    }
    open_for_times(path, 0)?.set_times(set)
}

/// `path` opened for its attributes and times, with `flags` besides the folders' own.
#[cfg(windows)]
fn open_for_times(path: &Path, flags: u32) -> io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES,
    };
    OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | flags)
        .open(path)
}

#[cfg(not(windows))]
fn open_for_times(path: &Path, _flags: u32) -> io::Result<std::fs::File> {
    OpenOptions::new().read(true).open(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    /// A file's and a folder's times set as given, one not given kept; the attributes set and cleared.
    #[test]
    fn times_and_attributes_are_set() {
        let temp = std::env::temp_dir().join(format!("nc-sdk-set-times-{}", std::process::id()));
        std::fs::create_dir_all(temp.join("sub")).unwrap();
        let file = temp.join("a.txt");
        std::fs::write(&file, "a").unwrap();
        let moment = UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        let times = SetTimes {
            modified: Some(moment),
            created: Some(moment - Duration::from_secs(60)),
            ..SetTimes::default()
        };
        set_times(&file, times).unwrap();
        set_times(&temp.join("sub"), times).unwrap();
        for path in [&file, &temp.join("sub")] {
            let meta = std::fs::metadata(path).unwrap();
            assert_eq!(meta.modified().unwrap(), moment, "{}", path.display());
            #[cfg(windows)]
            assert_eq!(meta.created().unwrap(), moment - Duration::from_secs(60));
        }
        set_attributes(&file, 0x1).unwrap();
        assert!(std::fs::metadata(&file).unwrap().permissions().readonly());
        set_attributes(&file, 0).unwrap();
        assert!(!std::fs::metadata(&file).unwrap().permissions().readonly());
        assert!(set_times(&temp.join("none"), times).is_err());
        std::fs::remove_dir_all(&temp).unwrap();
    }

    /// A file past `MAX_PATH` takes its attributes and times as a short one does.
    #[test]
    fn a_long_path_takes_them_too() {
        let temp = std::env::temp_dir().join(format!("nc-sdk-long-{}", std::process::id()));
        let deep = temp.join("a".repeat(120)).join("b".repeat(120));
        std::fs::create_dir_all(&deep).unwrap();
        let file = deep.join(format!("{}.txt", "c".repeat(60)));
        assert!(file.as_os_str().len() > 260, "past MAX_PATH");
        std::fs::write(&file, "x").unwrap();
        let moment = UNIX_EPOCH + Duration::from_secs(1_500_000_000);
        let times = SetTimes {
            modified: Some(moment),
            ..SetTimes::default()
        };
        set_times(&file, times).unwrap();
        set_attributes(&file, 0x1).unwrap();
        let meta = std::fs::metadata(&file).unwrap();
        assert!(meta.permissions().readonly());
        assert_eq!(meta.modified().unwrap(), moment);
        set_attributes(&file, 0).unwrap();
        std::fs::remove_dir_all(&temp).unwrap();
    }

    /// The access time set alone: the others kept as they were; then the write time alone keeps it.
    #[test]
    fn each_time_is_set_on_its_own() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("t.txt");
        std::fs::write(&file, "t").unwrap();
        let first = UNIX_EPOCH + Duration::from_secs(1_400_000_000);
        let all = SetTimes {
            created: Some(first),
            accessed: Some(first),
            modified: Some(first),
        };
        set_times(&file, all).unwrap();
        let accessed = first + Duration::from_secs(3600);
        let only_accessed = SetTimes {
            accessed: Some(accessed),
            ..SetTimes::default()
        };
        set_times(&file, only_accessed).unwrap();
        let meta = std::fs::metadata(&file).unwrap();
        assert_eq!(meta.accessed().unwrap(), accessed, "set");
        assert_eq!(meta.modified().unwrap(), first, "not given: kept");
        #[cfg(windows)]
        assert_eq!(meta.created().unwrap(), first, "not given: kept");
        let modified = first + Duration::from_secs(7200);
        let only_modified = SetTimes {
            modified: Some(modified),
            ..SetTimes::default()
        };
        set_times(&file, only_modified).unwrap();
        let meta = std::fs::metadata(&file).unwrap();
        assert_eq!(meta.modified().unwrap(), modified);
        assert_eq!(meta.accessed().unwrap(), accessed, "not given: kept");
        set_times(&file, SetTimes::default()).unwrap();
        assert_eq!(
            std::fs::metadata(&file).unwrap().modified().unwrap(),
            modified
        );
    }

    /// The attributes set as given, not only the read-only bit: hidden on, then all of them cleared by 0.
    #[cfg(windows)]
    #[test]
    fn the_attributes_are_set_as_given() {
        use std::os::windows::fs::MetadataExt;
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("h.txt");
        std::fs::write(&file, "h").unwrap();
        set_attributes(&file, 0x2 | 0x1).unwrap();
        let attributes = std::fs::metadata(&file).unwrap().file_attributes();
        assert_eq!(
            attributes & 0x3,
            0x3,
            "hidden and read-only: {attributes:#x}"
        );
        set_attributes(&file, 0x2).unwrap();
        let attributes = std::fs::metadata(&file).unwrap().file_attributes();
        assert_eq!(attributes & 0x3, 0x2, "read-only cleared: {attributes:#x}");
        set_attributes(&file, 0).unwrap();
        let attributes = std::fs::metadata(&file).unwrap().file_attributes();
        assert_eq!(attributes & 0x3, 0, "cleared: {attributes:#x}");
        assert!(set_attributes(&temp.path().join("none"), 0x1).is_err());
    }

    /// Review of the Linux implementation A1: read-only and back gives the owner's write bit only, never
    /// the group's or others'; an archive's mode is set as it is.
    #[cfg(not(windows))]
    #[test]
    fn unix_read_only_and_back_gives_no_one_else_a_write_bit() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("f");
        std::fs::write(&file, "f").unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o7777;
        set_unix_mode(&file, 0o640).unwrap();
        set_attributes(&file, 0x1).unwrap();
        assert_eq!(mode(&file), 0o440);
        set_attributes(&file, 0).unwrap();
        assert_eq!(mode(&file), 0o640);
        set_attributes(temp.path(), 0x10).unwrap();
        assert_eq!(
            mode(temp.path()) & 0o022,
            0,
            "a folder: no group or others' write"
        );
        set_unix_mode(&file, 0o755).unwrap();
        assert_eq!(mode(&file), 0o755 & !umask());
        // Review R1v C3: an archive's set-user-ID bit and a mode wider than the umask lets (tar's way).
        set_unix_mode(&file, 0o4777).unwrap();
        let expected = match effective_uid() {
            Some(0) => 0o4777,
            _ => 0o777 & !umask(),
        };
        assert_eq!(mode(&file), expected);
    }

    /// Review of the Linux implementation A3: an archive written anew is private while it is written,
    /// then takes the old one's mode; with no old one, a new file's.
    #[cfg(not(windows))]
    #[test]
    fn a_private_file_takes_the_rights_of_the_one_it_replaces() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o7777;
        let (old, new) = (temp.path().join("a.7z"), temp.path().join("a.7z.tmp"));
        std::fs::write(&old, "old").unwrap();
        set_unix_mode(&old, 0o640).unwrap();
        drop(create_new_private(&new).unwrap());
        assert_eq!(mode(&new), 0o600);
        assert!(create_new_private(&new).is_err(), "never one that is there");
        keep_rights(&old, &new).unwrap();
        assert_eq!(mode(&new), 0o640);
        keep_rights(&temp.path().join("none"), &new).unwrap();
        assert_eq!(mode(&new), 0o666 & !umask());
    }

    /// The archive attribute taken off, hidden kept; a file without it left; none there an error.
    #[cfg(windows)]
    #[test]
    fn the_archive_attribute_is_cleared_alone() {
        use std::os::windows::fs::MetadataExt;
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a.txt");
        std::fs::write(&file, "a").unwrap();
        set_attributes(&file, 0x20 | 0x2).unwrap();
        clear_archive(&file).unwrap();
        let attributes = std::fs::metadata(&file).unwrap().file_attributes();
        assert_eq!(attributes & 0x22, 0x2, "{attributes:#x}");
        clear_archive(&file).unwrap();
        assert!(clear_archive(&temp.path().join("none")).is_err());
    }
}
