//! The stubs the Linux port has replaced (`platform/linux`), still every other system's: a folder's
//! entries as `std` tells them, no change times, identities or watching, no local time, no Ctrl+A;
//! crossterm reads the terminal.

use std::fs::Metadata;
use std::io;
use std::path::Path;
use std::time::SystemTime;

use super::unsupported;
use crate::platform::files::{
    Accounts, Attributes, DirectoryRecord, FileProperties, FileTimes, WatchFlags,
};
use crate::platform::locale::LocalTime;

/// Hidden is a leading dot on Unix; there is no "system". A link to a folder is not told from one to a
/// file here.
pub fn attributes(path: &Path, metadata: &Metadata) -> Attributes {
    use std::os::unix::fs::MetadataExt;
    let hidden = path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'));
    Attributes::from_mode(metadata.mode(), hidden, metadata.is_dir(), false)
}

/// No owner's names told here.
pub fn owner_names(_metadata: &Metadata) -> Option<(String, String)> {
    None
}

/// The names' order as they are (Linux: far2l's).
pub fn compare_names(a: &str, b: &str) -> std::cmp::Ordering {
    a.cmp(b)
}

pub fn compare_wide_names(a: &[u16], b: &[u16]) -> std::cmp::Ordering {
    String::from_utf16_lossy(a).cmp(&String::from_utf16_lossy(b))
}

pub fn change_time(_path: &Path, _follow: bool) -> Option<SystemTime> {
    None
}

/// No one pass of its own here: the listing reads the folder through `std::fs`.
pub fn read_directory(
    _dir: &Path,
    _cancel: &std::sync::atomic::AtomicBool,
    _found: &mut dyn FnMut(DirectoryRecord),
) -> io::Result<()> {
    unsupported()
}

pub fn file_identity(_path: &Path) -> io::Result<(u32, u64)> {
    unsupported()
}

pub fn open_file_identity(_file: &std::fs::File) -> io::Result<(u32, u64)> {
    unsupported()
}

pub fn name_count(_path: &Path) -> io::Result<u32> {
    unsupported()
}

/// A folder on a device other than its parent's (a bind mount of the same one is not told here).
pub fn is_mount_point(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (Ok(own), Some(parent)) = (std::fs::symlink_metadata(path), path.parent()) else {
        return false;
    };
    own.is_dir() && std::fs::metadata(parent).is_ok_and(|parent| parent.dev() != own.dev())
}

/// Change notifications come with the port (inotify, FSEvents); until then panels refresh on Ctrl+R.
pub fn watch_dir(_dir: &Path, _flags: std::sync::Arc<WatchFlags>) -> io::Result<()> {
    unsupported()
}

/// Local time comes with the port (the TZ database).
pub fn from_local_time(_local: LocalTime) -> Option<SystemTime> {
    None
}

pub fn local_time(_time: SystemTime) -> Option<LocalTime> {
    None
}

/// The Unix model of ADR-0011 (mode, owner and group, times) comes with the port.
pub fn file_properties(_path: &Path) -> io::Result<FileProperties> {
    unsupported()
}

pub fn set_file_times(_path: &Path, _times: &FileTimes) -> io::Result<()> {
    unsupported()
}

pub fn set_owner(_path: &Path, _name: &str) -> io::Result<()> {
    unsupported()
}

pub fn modify_link(_link: &Path, _target: &str) -> io::Result<()> {
    unsupported()
}

/// Removes a file or a link (never followed).
pub fn remove_file(path: &Path) -> io::Result<()> {
    std::fs::remove_file(path)
}

/// Removes an empty folder or a link to one: a link to a folder is no folder on Unix (a junction is one
/// on Windows).
pub fn remove_empty_dir(path: &Path) -> io::Result<()> {
    match std::fs::remove_dir(path) {
        Err(error)
            if error.kind() == io::ErrorKind::NotADirectory
                && std::fs::symlink_metadata(path).is_ok_and(|own| own.is_symlink()) =>
        {
            std::fs::remove_file(path)
        }
        removed => removed,
    }
}

/// Makes one folder; fails if anything has the name.
pub fn create_dir(path: &Path) -> io::Result<()> {
    std::fs::create_dir(path)
}

pub fn set_group(_path: &Path, _name: &str) -> io::Result<()> {
    unsupported()
}

pub fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    unsupported()
}

pub fn set_immutable(_path: &Path, _on: bool) -> io::Result<()> {
    unsupported()
}

pub fn set_append(_path: &Path, _on: bool) -> io::Result<()> {
    unsupported()
}

/// No users or groups to list.
pub fn accounts() -> Accounts {
    Accounts::default()
}

/// No `file` asked here.
pub fn file_description(_path: &Path) -> Option<String> {
    None
}

/// No command runs here yet: the runners' model, as Windows', until a port.
pub const COMMANDS_IN_SHELL: bool = false;

/// far2l's `$p$# ` for a user.
pub fn prompt_mark() -> &'static str {
    "$ "
}

/// No file is told to be a program here.
pub fn program_start(
    _path: &std::path::Path,
    _attributes: Attributes,
) -> Option<crate::platform::process::ProgramStart> {
    None
}

/// FAR's drive menu here, not far2l's locations.
pub const LOCATION_MENU: bool = false;

/// No location menu here: nothing to unmount from it.
pub fn unmount_line(_path: &str, _force: bool) -> String {
    String::new()
}

pub fn mount_points(_keep: &dyn Fn(&str) -> bool) -> Vec<crate::platform::volumes::MountPoint> {
    Vec::new()
}

/// No cluster told here.
pub fn cluster_size(_path: &str) -> Option<u64> {
    None
}

/// No location menu, no favourites.
pub fn favorite_lines(_file: &Path) -> Vec<String> {
    Vec::new()
}

/// crossterm reads the input here.
pub const READS_CONSOLE: bool = false;

pub fn read_console(
    _wait: std::time::Duration,
) -> io::Result<Option<crate::platform::input::ConsoleRecord>> {
    unsupported()
}

pub fn begin_console_input(_mouse: bool) -> io::Result<()> {
    Ok(())
}

pub fn end_console_input() {}

pub fn set_console_mouse(_mouse: bool) -> io::Result<()> {
    Ok(())
}

/// Nothing is started here.
pub fn execute(
    _request: &crate::platform::process::Execution,
) -> Result<i32, crate::platform::process::ExecuteFailure> {
    Err(crate::platform::process::ExecuteFailure::CannotExecute {
        interpreter: false,
        error: io::Error::new(
            io::ErrorKind::Unsupported,
            "not available on this system yet",
        ),
    })
}

pub fn forget_variables(_names: &[&str]) {}

/// The port expands `$NAME` (Linux: far2l's words); until then the text stays as written.
pub fn expand_variables(text: &str, _value: &dyn Fn(&str) -> Option<String>) -> String {
    text.to_string()
}

pub fn open_with_association(_path: &Path) -> io::Result<()> {
    unsupported()
}

pub fn open_url(_url: &str) -> io::Result<()> {
    unsupported()
}

/// No POSIX shell offered here.
pub fn posix_shells() -> Vec<std::path::PathBuf> {
    Vec::new()
}

pub fn completion_programs(_start: &str, _path: &std::ffi::OsStr) -> Vec<String> {
    Vec::new()
}

pub fn completion_variables(_start: &str, _names: &[String]) -> Vec<String> {
    Vec::new()
}

// The files' copy, move, rights and links (Linux's are `platform/linux/copy.rs`, `metadata.rs`).
pub fn copy_file(
    _source: &Path,
    _destination: &Path,
    _report: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<()> {
    unsupported()
}

pub fn open_past_cache(_path: &Path) -> io::Result<std::fs::File> {
    unsupported()
}

pub fn read_security(_path: &Path) -> io::Result<crate::platform::files::SecurityDescriptor> {
    unsupported()
}

pub fn reset_security(_path: &Path) -> io::Result<()> {
    unsupported()
}

pub fn apply_kept(
    _path: &Path,
    _security: Option<&crate::platform::files::SecurityDescriptor>,
    _times: Option<&crate::platform::files::FileTimes>,
) -> crate::platform::files::Kept {
    crate::platform::files::Kept {
        rights: unsupported(),
        times: unsupported(),
    }
}

pub fn copy_folder_attributes(_source: &Path, _destination: &Path) -> io::Result<()> {
    unsupported()
}

pub fn copy_link(_source: &Path, _destination: &Path) -> io::Result<()> {
    unsupported()
}

pub fn make_link(
    _kind: crate::platform::files::NewLink,
    _target: &Path,
    _link: &Path,
) -> io::Result<()> {
    unsupported()
}

pub fn move_file(_source: &Path, _target: &Path, _replace: bool) -> io::Result<()> {
    unsupported()
}

/// The port's own replacement comes with it; saving falls back to a rename.
pub fn replace_file(
    _original: &Path,
    _replacement: &Path,
) -> Result<(), crate::platform::files::Replaced> {
    Err(crate::platform::files::Replaced::Untouched)
}

pub fn set_read_only(_path: &Path, _read_only: bool) -> io::Result<()> {
    unsupported()
}

/// far2l's process list here comes with the port (`proc_listpids`, `sysctl`).
pub fn processes() -> io::Result<Vec<crate::platform::process::ProcessFacts>> {
    unsupported()
}

pub fn end_process(_pid: u32, _signal: crate::platform::process::EndSignal) -> io::Result<()> {
    unsupported()
}

pub fn process_alive(_pid: u32) -> bool {
    false
}

pub fn process_folder(_pid: u32) -> Option<std::path::PathBuf> {
    None
}

/// The Finder's Trash comes with the port.
pub fn move_to_trash(_path: &Path) -> io::Result<()> {
    unsupported()
}

/// No shell to ask here.
pub fn can_recycle(_object: &Path) -> Option<bool> {
    None
}

/// The Finder's Trash comes with the port.
pub fn has_recycle_bin(_root: &str) -> bool {
    false
}

/// No Recycle Bin here: nothing to measure.
pub fn recycle_bin_capacity(_root: &str) -> Option<u64> {
    None
}
