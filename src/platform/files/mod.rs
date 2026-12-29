//! Files: the attribute model, link kinds, what a directory listing adds to `std`, the order of names
//! and whether their case matters, the path rules, copying and moving with the system's own calls, the
//! Recycle Bin.

mod attributes;
mod link_kind;
mod os_names;
mod own_copies;
pub mod paths;
mod private_folder;
mod properties;
mod setting;
mod watch;

use std::borrow::Cow;

pub use attributes::{
    Attributes, BROKEN, DEVICE_BLOCK, DEVICE_CHAR, DEVICE_FIFO, DEVICE_SOCK, EXECUTABLE, Flag,
};
pub use link_kind::LinkKind;
pub use os_names::{AsText, name_text, os_bytes, os_name, os_path, path_of_bytes, path_text};
pub use own_copies::{remove_own_file, remove_own_folder};
#[cfg(unix)]
pub use private_folder::is_own;
pub use private_folder::{new_private_folder, remove_dead_private_folders, runtime_folder};
#[cfg(any(not(windows), test))]
pub use properties::FsFlags;
pub use properties::{Accounts, FileProperties, LinkFacts, UnixFacts};
pub use setting::Setting;
pub(in crate::platform) use watch::WatchFlags;
pub use watch::{DirWatch, watch_dir};

pub use super::os::{
    accounts, add_marks, alternate_streams, apply_kept, attributes, can_recycle, change_time,
    compare_names, compare_wide_names, copy_file, copy_file_decrypting, copy_folder_attributes,
    copy_link, create_dir, exact_path, exists_like, file_description, file_holders, file_identity,
    file_properties, file_type_name, first_file_like, is_mount_point, is_plain_name, link_target,
    loses_encryption, make_link, may_be_held, modify_link, move_file, move_to_trash, name_count,
    open_file_identity, open_past_cache, owner_names, read_directory, read_security,
    remove_empty_dir, remove_file, remove_reparse_point, reparse_tag, replace_file, reset_security,
    set_append, set_attributes, set_compressed, set_encrypted, set_file_times, set_group,
    set_immutable, set_mode, set_owner, set_read_only, set_sparse, show_properties,
};

/// Whether a new copy takes what its folder passes on by itself (Windows' inherited ACL): "Inherit"
/// changes then only what went by a rename, as FAR's `ResetSecurity` (stage review R7L.14, finding 3).
pub const COPY_INHERITS_RIGHTS: bool = cfg!(windows);

/// `path` opened to be written over from its start (truncated); as root on Linux never through a link
/// of another user (stage review R7L.14, finding 2: a copy over a file with several names wrote into
/// whatever a stranger's link led to).
pub fn open_to_overwrite(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    open_held(path, true)
}

/// `path` opened to be written into where it is (F5's Append, the viewer's typed bytes): as root on Linux
/// never through a link of another user, as [`open_to_overwrite`] (review R1v C7).
pub fn open_to_write(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    open_held(path, false)
}

fn open_held(path: &std::path::Path, truncate: bool) -> std::io::Result<std::fs::File> {
    #[cfg(target_os = "linux")]
    let held = super::os::held(path)?;
    #[cfg(target_os = "linux")]
    let path = held.path.as_path();
    std::fs::OpenOptions::new()
        .write(true)
        .truncate(truncate)
        .open(path)
}

/// How putting a saved file in place of the old one (`replace_file`) went wrong.
#[derive(Debug)]
pub enum Replaced {
    /// Nothing changed: the old file and the new one are both where they were.
    Untouched,
    /// The old file is gone and the new one is still under its own name (Windows'
    /// `ERROR_UNABLE_TO_MOVE_REPLACEMENT` without a backup name): the caller must put it in place.
    Moved,
}

/// Who holds a file open (FAR's `get_locking_processes`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holders {
    /// At most five, each as `name (PID 7, application, [service])`.
    pub programs: Vec<String>,
    /// How many more the system knows of.
    pub more: usize,
    pub notes: Vec<HoldNote>,
}

/// Why a holder cannot simply be asked to let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldNote {
    OtherSession,
    CriticalProcess,
    CriticalService,
    ThisProcess,
}

/// The links FAR makes (Alt+F6's "Link type", `ReparsePointTypes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewLink {
    /// Another name of the same file.
    Hard,
    /// A folder link to a full path.
    Junction,
    /// A symbolic link, to a folder when the target is one.
    Symbolic,
    SymbolicFile,
    SymbolicFolder,
}

/// A file's times; one that is `None` is left as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileTimes {
    pub created: Option<std::time::SystemTime>,
    pub accessed: Option<std::time::SystemTime>,
    pub modified: Option<std::time::SystemTime>,
    pub changed: Option<std::time::SystemTime>,
}

/// The access rights of a file, kept to be given to another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityDescriptor(pub(in crate::platform) Vec<u64>);

#[cfg(all(test, windows))]
impl SecurityDescriptor {
    /// The rules without the header: writing a descriptor does not carry all its control bits over.
    pub fn rules(&self) -> &[u64] {
        &self.0[1..]
    }
}

/// How giving a copy its access rights and its times went.
#[derive(Debug)]
pub struct Kept {
    pub rights: std::io::Result<()>,
    pub times: std::io::Result<()>,
}

/// One entry of a directory as one pass over it gives it (`read_directory`, FAR's `enum_files`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirectoryRecord {
    pub name: std::ffi::OsString,
    pub attributes: Attributes,
    pub size: u64,
    /// Space on disk (FAR's "Allocated"); `None` where the system does not say.
    pub allocated: Option<u64>,
    pub created: Option<std::time::SystemTime>,
    pub accessed: Option<std::time::SystemTime>,
    pub modified: Option<std::time::SystemTime>,
    /// Last change of the entry's data or attributes (FAR's "Change time").
    pub changed: Option<std::time::SystemTime>,
    /// The kind of a link or other special entry; `None` for everything else and when the system
    /// could not say.
    pub link: Option<LinkKind>,
    /// Its owner's and its group's names (a number for one without a name); Unix's (far2l's `O` and
    /// `U` columns: review of the Linux implementation D8).
    pub owner: Option<String>,
    pub group: Option<String>,
}

/// Whether two names that differ only by case are two names (Unix) or one (Windows).
pub const NAMES_DIFFER_BY_CASE: bool = super::os::NAMES_DIFFER_BY_CASE;

/// Whether a folder lists its names in their order already (NTFS's B-tree, as FAR's walks see them);
/// Unix's `readdir` gives them as the file system keeps them (ext4: by hash).
pub const LISTS_IN_NAME_ORDER: bool = cfg!(windows);

/// far2l's `IntChDir`: whether an absolute path typed on a provider's panel may be a local folder
/// (Unix's start with `/`); Windows' have a drive or a share, which leave the provider by themselves.
pub const SLASH_PATHS_MAY_BE_LOCAL: bool = cfg!(unix);

/// A folder that cannot be entered: FAR asks "Jump to the nearest existing folder?" (`TryParentFolder`,
/// Yes / No); far2l offers Ignore / Retry, and "Get out" when the folder above failed (`SetDirectory`).
pub const NEAREST_FOLDER_QUESTION: bool = cfg!(windows);

/// A copy's or a move's target name with `*` or `?` makes each name anew: by FAR's rules on Windows
/// (`ConvertWildcards`, as Windows' `ren` reads them), by far2l's older ones on Unix, where a `.` in
/// the name is taken by `?` and `*.ext` ends at the name's last dot.
pub const OLDER_NAME_MASKS: bool = cfg!(unix);

/// The device a copy to "nowhere" names in its progress: Windows' `NUL`, Unix' `/dev/null`.
pub const NULL_DEVICE: &str = if cfg!(windows) {
    r"\\.\NUL"
} else {
    "/dev/null"
};

/// A copy's target that is the null device: every file read, nothing written. FAR's `CheckNulOrCon` on
/// Windows (`nul` or `con`, alone or before a separator, after a `\\?\`, `\\.\` or `\??\` too); on Unix
/// `/dev/null` (far2l writes into the device; reading alone is the same and never asks for sudo).
pub fn is_null_target(typed: &str) -> bool {
    if cfg!(unix) {
        return typed.trim_end_matches('/') == "/dev/null";
    }
    let bare = [r"\\?\", r"\\.\", r"\??\"]
        .iter()
        .find_map(|prefix| typed.strip_prefix(prefix))
        .unwrap_or(typed);
    let device = bare
        .get(..3)
        .filter(|name| name.eq_ignore_ascii_case("nul") || name.eq_ignore_ascii_case("con"));
    let rest = bare.get(3..).unwrap_or("");
    device.is_some() && (rest.is_empty() || rest.starts_with(['\\', '/']))
}

/// Whether a read-only file must be made writable to be deleted (Windows' attribute); on Unix who may
/// delete is the folder's permission.
pub const READ_ONLY_BLOCKS_DELETE: bool = cfg!(windows);

/// Whether the Recycle Bin may take a name ending with a space or a dot for another one (Windows' shell
/// drops such ends); the freedesktop Trash renames the object as it is.
pub const TRASH_TRIMS_NAMES: bool = cfg!(windows);

/// Whether a folder may be made a junction and a symbolic link be made for a file or a folder as such
/// (Windows' kinds); Unix has hard and symbolic links only (far2l's Alt+F6, its F7 makes no link).
pub const WINDOWS_LINK_KINDS: bool = cfg!(windows);

/// Whether F5 offers far2l's three ways of copying a symbolic link, "smartly" the first one, rather
/// than FAR's "Copy contents of symbolic links".
pub const LINK_COPY_CHOICE: bool = cfg!(unix);

/// The bin deleted objects go to, as the system names it (far2l's "Trash": review of the Linux
/// implementation D11).
pub const TRASH_NAME: &str = if cfg!(windows) {
    "Recycle Bin"
} else {
    "Trash"
};

/// Options > System's box for it.
pub const DELETE_TO_TRASH: &str = if cfg!(windows) {
    "&Delete to Recycle Bin"
} else {
    "&Delete to Trash"
};

/// The panels' owner (`O`) and group (`U`) columns are drawn (far2l's, Unix's: review D8).
pub const OWNER_COLUMNS: bool = cfg!(unix);

/// A filter's and a highlighting group's attributes are Windows' (else far2l's Unix ones: review D3).
pub const WINDOWS_ATTRIBUTES: bool = cfg!(windows);

/// Whether a change of a link's mode, owner or times reaches what it leads to (Unix' `chmod`, `chown`,
/// `utimensat`); Windows' attributes and times of a link are its own.
pub const CHANGES_GO_THROUGH_LINKS: bool = cfg!(unix);

/// Whether a save writes over the file itself (far2l's `FileEditor::SaveFile`): on Unix the file keeps
/// its inode, so its ACL, extended attributes (an SELinux label), owner and other names; Windows'
/// `ReplaceFile` carries them across the rename of a whole new file.
pub const SAVES_IN_PLACE: bool = cfg!(unix);

/// Whether F8 deletes to the Recycle Bin at first start: FAR's yes on Windows; far2l's no elsewhere
/// (its `DeleteToRecycleBin` default 0; owner 2026-11-25).
pub const TRASH_BY_DEFAULT: bool = cfg!(windows);

/// Whether the program may write in `folder` (or make it, when it is not there yet): its settings go
/// beside it then. Windows' program is portable: always.
pub fn may_write_in(folder: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use rustix::fs::Access;
        let there = (folder.ancestors()).find(|place| place.exists());
        there.is_some_and(|place| {
            rustix::fs::access(place, Access::WRITE_OK | Access::EXEC_OK).is_ok()
        })
    }
    #[cfg(not(unix))]
    {
        let _ = folder;
        true
    }
}

/// A new file (one there is an error) only its owner may read or write until it is given a mode of its
/// own: a save's or a copy's temporary file must not show a private file's text meanwhile (Unix 0600;
/// Windows' takes its folder's rights, as std makes it).
pub fn create_new_private(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// A file made by [`create_new_private`] that is to be a new file of its own: the mode a new file gets
/// (Unix: 0666 less the `umask`); nothing to do on Windows.
pub fn end_private(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        reset_security(path)
    }
    #[cfg(windows)]
    {
        let _ = path;
        Ok(())
    }
}

/// `to` given `from`'s owner and group where the system lets it (Unix: a user may give only a group of
/// their own, root any); nothing on Windows, where a file's rights come from its folder.
pub fn copy_owner(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // As root never through a link put in the copy's place (stage review R7L.14, finding 2).
        #[cfg(target_os = "linux")]
        let held = super::os::held(to)?;
        #[cfg(target_os = "linux")]
        let to = held.path.as_path();
        let (from, now) = (std::fs::metadata(from)?, std::fs::metadata(to)?);
        if (from.uid(), from.gid()) == (now.uid(), now.gid()) {
            return Ok(());
        }
        std::os::unix::fs::chown(to, Some(from.uid()), Some(from.gid()))
    }
    #[cfg(windows)]
    {
        let _ = (from, to);
        Ok(())
    }
}

/// What a copy of the file `path` of `size` bytes takes on a disk: on Linux its blocks, a sparse file's
/// holes being copied as holes; elsewhere its size.
pub fn space_needed(path: &std::path::Path, size: u64) -> u64 {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).map_or(size, |metadata| {
            metadata.blocks().saturating_mul(512).min(size)
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        size
    }
}

/// `name` as names are compared on this system: lower case where case does not matter, as it is
/// where it does (masks, quick comparisons).
pub fn fold_case(name: &str) -> Cow<'_, str> {
    if NAMES_DIFFER_BY_CASE {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(name.to_lowercase())
    }
}

/// Whether two paths, as text, name the same place: case aside where it does not matter, and a
/// separator at the end aside. Plain ASCII paths make no new strings.
pub fn same_path(a: &str, b: &str) -> bool {
    let a = a.trim_end_matches(std::path::is_separator);
    let b = b.trim_end_matches(std::path::is_separator);
    if NAMES_DIFFER_BY_CASE || a == b {
        return a == b;
    }
    if a.is_ascii() && b.is_ascii() {
        return a.eq_ignore_ascii_case(b);
    }
    a.to_lowercase() == b.to_lowercase()
}

/// [`same_path`] of two OS paths.
pub fn same_place(a: &std::path::Path, b: &std::path::Path) -> bool {
    same_path(&a.to_string_lossy(), &b.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FAR's `CheckNulOrCon` on Windows, `/dev/null` on Unix.
    #[test]
    fn the_null_target_is_far_s_nul_or_con_and_unix_dev_null() {
        let windows = [
            ("nul", true),
            ("NUL", true),
            ("con", true),
            (r"nul\", true),
            (r"nul\x.txt", true),
            (r"\\?\nul", true),
            (r"\\.\NUL\", true),
            (r"\??\con", true),
            ("null", false),
            ("nul.txt", false),
            ("console", false),
            (r"C:\nul", false),
            ("nu", false),
        ];
        for (typed, null) in windows {
            assert_eq!(is_null_target(typed), cfg!(windows) && null, "{typed}");
        }
        for (typed, null) in [
            ("/dev/null", true),
            ("/dev/null/", true),
            ("/dev/nul", false),
        ] {
            assert_eq!(is_null_target(typed), cfg!(unix) && null, "{typed}");
        }
    }

    #[test]
    fn case_follows_the_system() {
        if NAMES_DIFFER_BY_CASE {
            assert_eq!(fold_case("ReadMe"), "ReadMe");
            assert!(!same_path("/home/A", "/home/a"));
        } else {
            assert_eq!(fold_case("ReadMe"), "readme");
            assert!(same_path(r"C:\Work\", r"c:\work"));
            assert!(same_path("C:\\Пример", "c:\\пРИМЕР"));
            assert!(same_place(
                std::path::Path::new(r"D:\A"),
                std::path::Path::new(r"d:\a\")
            ));
        }
        assert!(!same_path("a", "b"));
    }
}
