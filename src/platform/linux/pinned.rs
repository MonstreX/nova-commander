//! Paths as root goes along them (review of the Linux implementation C3). The helper, and the program
//! run by root, act by the full paths a job names, while another user may change a folder on the way
//! between the job's look and the act: a folder swapped for a link to `/etc` would have root's delete
//! take `/etc/shadow`. As root a path is walked here one name at a time, each folder opened by its
//! descriptor without following a link, and a link on the way followed only when it is root's or the
//! user's own (the one the helper acts for); the act is then done in the folder so opened (`unlinkat`,
//! `mkdirat`, `renameat`, `openat`, `symlinkat`, `linkat`) or on the object so opened (through
//! `/proc/self/fd`). Not as root the system's
//! own walk is kept: what a user can reach through a stranger's link they could reach anyway, and the
//! kernel's `protected_symlinks` still guards the shared folders.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use rustix::fs::{AtFlags, CWD, FileType, Mode, OFlags, RenameFlags};
use rustix::io::Errno;

/// Links followed on one path at most, as the kernel's (`ELOOP` past it).
const MAX_LINKS: u32 = 40;
/// No user: the helper has not been told whom it acts for.
const NOBODY: u32 = u32::MAX;

/// The user the helper acts for (its client's, `SO_PEERCRED`).
static CLIENT: AtomicU32 = AtomicU32::new(NOBODY);

/// The helper acts for `uid` from now on: that user's links are followed as root's are.
pub fn act_for(uid: u32) {
    CLIENT.store(uid, Ordering::Relaxed);
}

/// The user the helper acts for; `None` in the program itself.
pub(super) fn client() -> Option<u32> {
    Some(CLIENT.load(Ordering::Relaxed)).filter(|&uid| uid != NOBODY)
}

/// A folder opened by its descriptor and a name in it: where an object is made, removed or renamed.
pub(super) struct Pinned {
    pub dir: OwnedFd,
    pub name: OsString,
}

fn as_root() -> bool {
    rustix::process::geteuid().is_root()
}

/// Whose links root follows: root's own, the user's it acts for, and the one who ran it.
fn trusted_as_root(owner: u32) -> bool {
    owner == 0 || Some(owner) == client() || owner == rustix::process::getuid().as_raw()
}

/// `path`'s folder opened and its last name, which is not followed (a link there is the link).
pub(super) fn pin(path: &Path) -> io::Result<Pinned> {
    if as_root() {
        return walk(path, false, &trusted_as_root);
    }
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the root is in no folder",
        ));
    };
    // A name alone is in the current folder.
    let parent = match parent.as_os_str().is_empty() {
        true => Path::new("."),
        false => parent,
    };
    let dir = rustix::fs::openat(
        CWD,
        parent,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    Ok(Pinned {
        dir,
        name: name.to_os_string(),
    })
}

/// What `path` leads to, opened (`O_PATH`): a link at its end followed as one on the way is.
pub(super) fn object(path: &Path) -> io::Result<OwnedFd> {
    if as_root() {
        return object_trusting(path, &trusted_as_root);
    }
    Ok(rustix::fs::openat(
        CWD,
        path,
        OFlags::PATH | OFlags::CLOEXEC,
        Mode::empty(),
    )?)
}

/// [`object`] with the links of the owners `trusted` takes followed.
pub(super) fn object_trusting(path: &Path, trusted: &dyn Fn(u32) -> bool) -> io::Result<OwnedFd> {
    let at = walk(path, true, trusted)?;
    let object = rustix::fs::openat(
        &at.dir,
        &at.name,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    // Made a link since it was looked at: not followed unchecked.
    if FileType::from_raw_mode(rustix::fs::fstat(&object)?.st_mode) == FileType::Symlink {
        return Err(Errno::LOOP.into());
    }
    Ok(object)
}

/// A path to the object `object` opened whatever becomes of the names on the way: the system's own
/// link to it (`/proc/self/fd/N`); `path` itself where `/proc` is not there.
pub(super) fn through(object: &impl AsRawFd, path: &Path) -> PathBuf {
    let own = PathBuf::from(format!("/proc/self/fd/{}", object.as_raw_fd()));
    if own.exists() {
        own
    } else {
        path.to_path_buf()
    }
}

/// The object a path leads to, held open, and a path to it that stays its own whatever becomes of the
/// names on the way ([`object`] and [`through`]).
pub struct Held {
    _object: OwnedFd,
    pub path: PathBuf,
}

/// [`Held`] for `path`: the program's own acts by path (a mode, an owner, times, a file written over)
/// as root never go through a link of another user (stage review R7L.14, finding 2); not as root the
/// path's object as the system's walk finds it.
pub fn held(path: &Path) -> io::Result<Held> {
    let object = object(path)?;
    let path = through(&object, path);
    Ok(Held {
        _object: object,
        path,
    })
}

/// `path` walked from the root a name at a time: each folder opened without following a link, a link
/// followed only when `trusted` takes its owner; the last name followed too when `follow_last`.
pub(super) fn walk(
    path: &Path,
    follow_last: bool,
    trusted: &dyn Fn(u32) -> bool,
) -> io::Result<Pinned> {
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a full path", path.display()),
        ));
    }
    let root = || {
        rustix::fs::open(
            "/",
            OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
    };
    let mut dir = root()?;
    let mut pending = names(path);
    let mut links = 0;
    while let Some(name) = pending.pop() {
        if name == ".." {
            dir = open_folder(&dir, OsStr::new(".."))?;
            continue;
        }
        let last = pending.is_empty();
        if last && !follow_last {
            return Ok(Pinned { dir, name });
        }
        let own = rustix::fs::statat(&dir, &name, AtFlags::SYMLINK_NOFOLLOW)?;
        if FileType::from_raw_mode(own.st_mode) == FileType::Symlink {
            links += 1;
            if links > MAX_LINKS {
                return Err(Errno::LOOP.into());
            }
            if !trusted(own.st_uid) {
                // The path is the dialog's own line above the message.
                return Err(io::Error::other(
                    "A link of another user on the way is not followed as root",
                ));
            }
            let target = rustix::fs::readlinkat(&dir, &name, Vec::new())?;
            let target = Path::new(OsStr::from_bytes(target.as_bytes()));
            if target.is_absolute() {
                dir = root()?;
            }
            pending.extend(names(target));
            continue;
        }
        if last {
            return Ok(Pinned { dir, name });
        }
        dir = open_folder(&dir, &name)?;
    }
    // Nothing named last: `/` itself, a link to it, `a/..` (stage review R7L.14, finding 8). The
    // folder walked to is the object, in itself as `.`.
    Ok(Pinned {
        dir,
        name: OsString::from("."),
    })
}

/// A folder in `dir`, never through a link (one put there meanwhile fails: `ENOTDIR`).
fn open_folder(dir: &OwnedFd, name: &OsStr) -> io::Result<OwnedFd> {
    Ok(rustix::fs::openat(
        dir,
        name,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?)
}

/// The names of `path` to walk, the first last (a stack).
fn names(path: &Path) -> Vec<OsString> {
    path.components()
        .rev()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_os_string()),
            Component::ParentDir => Some(OsString::from("..")),
            _ => None,
        })
        .collect()
}

fn is_link_at(at: &Pinned) -> bool {
    is_link_in(&at.dir, &at.name)
}

fn is_link_in(dir: &OwnedFd, name: &OsStr) -> bool {
    rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)
        .is_ok_and(|own| FileType::from_raw_mode(own.st_mode) == FileType::Symlink)
}

/// Removes a file or a link (never followed) in its folder as opened.
pub fn remove_file(path: &Path) -> io::Result<()> {
    let at = pin(path)?;
    Ok(rustix::fs::unlinkat(&at.dir, &at.name, AtFlags::empty())?)
}

/// Removes an empty folder, or a link to one (a link is no folder on Unix), in its folder as opened.
pub fn remove_empty_dir(path: &Path) -> io::Result<()> {
    let at = pin(path)?;
    match rustix::fs::unlinkat(&at.dir, &at.name, AtFlags::REMOVEDIR) {
        Err(Errno::NOTDIR) if is_link_at(&at) => {
            Ok(rustix::fs::unlinkat(&at.dir, &at.name, AtFlags::empty())?)
        }
        removed => Ok(removed?),
    }
}

/// Makes one folder in its parent as opened; fails if anything has the name.
pub fn create_dir(path: &Path) -> io::Result<()> {
    let at = pin(path)?;
    Ok(rustix::fs::mkdirat(
        &at.dir,
        &at.name,
        Mode::from_raw_mode(0o777),
    )?)
}

/// A symbolic link leads to `target` from now on (far2l: `unlink` and `symlink`): a new link under a
/// passing name is exchanged with the old one, so the old one stays if the new one cannot be made, and
/// a file or a folder put in the link's place meanwhile is put back, not replaced (review C3).
pub fn modify_link(link: &Path, target: &str) -> io::Result<()> {
    let at = pin(link)?;
    if !is_link_at(&at) {
        return Err(not_a_link(link));
    }
    let mut passing = at.name.clone();
    passing.push(format!(".nc-link-{}", std::process::id()));
    rustix::fs::symlinkat(target, &at.dir, &passing)?;
    let forget = |error: io::Error| {
        let _ = rustix::fs::unlinkat(&at.dir, &passing, AtFlags::empty());
        error
    };
    match rustix::fs::renameat_with(&at.dir, &passing, &at.dir, &at.name, RenameFlags::EXCHANGE) {
        Ok(()) => {
            if is_link_in(&at.dir, &passing) {
                return rustix::fs::unlinkat(&at.dir, &passing, AtFlags::empty())
                    .map_err(io::Error::from);
            }
            rustix::fs::renameat_with(&at.dir, &passing, &at.dir, &at.name, RenameFlags::EXCHANGE)?;
            Err(forget(not_a_link(link)))
        }
        // A file system that cannot exchange: the link was looked at just before.
        Err(Errno::INVAL | Errno::NOSYS) => {
            rustix::fs::renameat(&at.dir, &passing, &at.dir, &at.name)
                .map_err(|error| forget(error.into()))
        }
        Err(error) => Err(forget(error.into())),
    }
}

fn not_a_link(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("{} is no symbolic link", path.display()),
    )
}

#[cfg(test)]
#[path = "pinned_tests.rs"]
mod tests;
