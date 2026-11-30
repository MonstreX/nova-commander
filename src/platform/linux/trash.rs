//! The freedesktop Trash (S7.5-trash; the Trash specification 1.0): far2l hands an object to the
//! desktop's tools (its `trash.sh`: kioclient, trash-put, gio, ...); here the specification itself, so the
//! Trash works with no tool installed and the desktops see what went there. An object on the home's
//! file system goes to `$XDG_DATA_HOME/Trash`, one on another to its top folder's `.Trash/$uid` (an
//! administrator's sticky `.Trash`) or `.Trash-$uid`; always by a rename on its own file system, so
//! nothing is copied and no size is too big. The optional `directorysizes` cache is not kept. The
//! helper, root acting for a user, puts what that user deletes into that user's Trash, what it makes
//! there theirs (review of the Linux implementation A7: root's HOME took it to `/root`'s; far2l's
//! `trash.sh` under sudo does so still).

use std::ffi::OsStr;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// The sticky bit an administrator's shared `.Trash` must have.
const STICKY: u32 = 0o1000;
/// Linux's `NAME_MAX`: a name's bytes at most.
const NAME_MAX: usize = 255;
/// What a kept name may take of it: room for `.trashinfo` and a number (`.99999`).
const KEPT_NAME_MAX: usize = NAME_MAX - ".trashinfo".len() - 6;

/// Whose Trash an object goes to.
#[derive(Debug, Clone, Copy)]
struct User {
    uid: u32,
    /// Their group, for what root makes for them.
    gid: Option<u32>,
    /// Root makes the Trash's folders and files for them: each is given to them.
    given: bool,
}

impl User {
    /// The user the helper acts for while it runs as root for them, else the one running.
    fn current() -> Self {
        match super::pinned::client() {
            Some(uid) if uid != 0 && rustix::process::geteuid().is_root() => Self {
                uid,
                gid: super::accounts::home_of(uid).map(|(_, gid)| gid),
                given: true,
            },
            _ => Self {
                uid: rustix::process::getuid().as_raw(),
                gid: None,
                given: false,
            },
        }
    }

    /// What root made for the user given to them; nothing to do otherwise.
    fn give(&self, path: &Path) -> io::Result<()> {
        if !self.given {
            return Ok(());
        }
        let uid = rustix::fs::Uid::from_raw(self.uid);
        let gid = self.gid.map(rustix::fs::Gid::from_raw);
        let no_follow = rustix::fs::AtFlags::SYMLINK_NOFOLLOW;
        Ok(rustix::fs::chownat(
            rustix::fs::CWD,
            path,
            Some(uid),
            gid,
            no_follow,
        )?)
    }
}

/// Moves a file, a link (not followed) or a whole folder to the Trash of its file system.
pub fn move_to_trash(path: &Path) -> io::Result<()> {
    let user = User::current();
    let (object, device) = object_of(path)?;
    let trash = trash_for_user(user, &home_trash(user)?, &object, device, true)?;
    trash.put(&object)
}

/// Whether `object` has a Trash to go to (far2l's question says "delete" where it has none); `None` for
/// an object that cannot be looked at.
pub fn can_recycle(object: &Path) -> Option<bool> {
    let user = User::current();
    let (object, device) = object_of(object).ok()?;
    let home = home_trash(user).ok()?;
    Some(trash_for_user(user, &home, &object, device, false).is_ok())
}

/// Every file system may have one: whether an object's has is asked of the object (`can_recycle`).
pub fn has_recycle_bin(_root: &str) -> bool {
    true
}

/// The Trash renames on the object's own file system: nothing is too big for it.
pub fn recycle_bin_capacity(_root: &str) -> Option<u64> {
    None
}

/// The object's whole path through its folder's real one (a link on the way leads to another file system)
/// and the device it is on (a link's own, not its target's).
fn object_of(path: &Path) -> io::Result<(PathBuf, u64)> {
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a full path", path.display()),
        ));
    }
    let device = fs::symlink_metadata(path)?.dev();
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the root cannot go to the Trash",
        ));
    };
    // A mount point is no object of its file system's parent: no Trash folder made for it (review).
    if fs::metadata(folder)?.dev() != device {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a mount point cannot go to the Trash",
        ));
    }
    Ok((real_folder(folder)?.join(name), device))
}

/// A folder's real path, found as root goes along it (`pinned`: review C3), through the system's own
/// link to it; `canonicalize` where `/proc` is not there.
fn real_folder(folder: &Path) -> io::Result<PathBuf> {
    let opened = super::pinned::object(folder)?;
    let own = super::pinned::through(&opened, folder);
    match own != folder {
        true => fs::read_link(own).or_else(|_| fs::canonicalize(folder)),
        false => fs::canonicalize(folder),
    }
}

/// A Trash: its folder, the top folder the paths it keeps are relative to (none for the home's), and
/// whose it is.
struct Trash {
    folder: PathBuf,
    top: Option<PathBuf>,
    user: User,
}

/// [`trash_for_user`] for the user whose Trash it is now.
#[cfg(test)]
fn trash_for(home: &Path, object: &Path, device: u64, make: bool) -> io::Result<Trash> {
    trash_for_user(User::current(), home, object, device, make)
}

/// The Trash of `user` `object` on `device` goes to, `home` their home Trash; `make`: its folders made
/// where missing, else only whether they could be.
fn trash_for_user(
    user: User,
    home: &Path,
    object: &Path,
    device: u64,
    make: bool,
) -> io::Result<Trash> {
    // The object's path is a real one: so is the home Trash's here (a home through a link).
    let real = real_path(home);
    if object.starts_with(&real) || real.starts_with(object) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the Trash cannot take itself or what is in it",
        ));
    }
    if device_of_nearest(home) == Some(device) {
        if make {
            make_folder(home, true, user)?;
        }
        return Ok(Trash {
            folder: home.to_path_buf(),
            top: None,
            user,
        });
    }
    let top = top_folder(object, device);
    let uid = user.uid.to_string();
    let shared = top.join(".Trash");
    if is_shared_trash(&shared) {
        let own = shared.join(&uid);
        if usable(&own, make, user) {
            return Ok(Trash {
                folder: own,
                top: Some(top),
                user,
            });
        }
    }
    let own = top.join(format!(".Trash-{uid}"));
    if usable(&own, make, user) {
        return Ok(Trash {
            folder: own,
            top: Some(top),
            user,
        });
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("no Trash can be made in {}", top.display()),
    ))
}

/// `$XDG_DATA_HOME/Trash`, `~/.local/share/Trash` without it (the specification's home Trash); for the
/// user root acts for, `.local/share/Trash` in the home the system knows for them (their environment
/// is not root's).
fn home_trash(user: User) -> io::Result<PathBuf> {
    if user.given {
        let (home, _) = super::accounts::home_of(user.uid).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                crate::lang::msg!(TrashNoUserHome, "the user has no home folder").text(),
            )
        })?;
        return Ok(home.join(".local/share/Trash"));
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|data| data.is_absolute())
        .or_else(|| {
            let home = PathBuf::from(std::env::var_os("HOME")?);
            home.is_absolute().then(|| home.join(".local/share"))
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                crate::lang::msg!(TrashNoHome, "no home folder (HOME)").text(),
            )
        })?;
    Ok(data.join("Trash"))
}

/// `path` through the real path of its nearest folder that is there, the rest as it is.
fn real_path(path: &Path) -> PathBuf {
    for there in path.ancestors() {
        if let Ok(real) = fs::canonicalize(there) {
            let rest = path.strip_prefix(there).unwrap_or(Path::new(""));
            return match rest.as_os_str().is_empty() {
                true => real,
                false => real.join(rest),
            };
        }
    }
    path.to_path_buf()
}

/// The device of `path`, or of its nearest folder that is there (the home Trash may be made yet).
fn device_of_nearest(path: &Path) -> Option<u64> {
    (path.ancestors()).find_map(|folder| fs::metadata(folder).ok().map(|metadata| metadata.dev()))
}

/// The top folder of the file system `object` is on: its highest folder on the same device.
fn top_folder(object: &Path, device: u64) -> PathBuf {
    let mut top = object.parent().unwrap_or(object).to_path_buf();
    while let Some(up) = top.parent() {
        if fs::metadata(up).map(|metadata| metadata.dev()).ok() != Some(device) {
            break;
        }
        top = up.to_path_buf();
    }
    top
}

/// An administrator's `.Trash`: a folder with the sticky bit, not a link (the specification's checks).
fn is_shared_trash(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.is_dir() && metadata.mode() & STICKY != 0)
}

/// Whether the user's own Trash folder `path` is there or can be made (made when `make`): a folder of
/// theirs, not a link.
fn usable(path: &Path, make: bool, user: User) -> bool {
    match fs::symlink_metadata(path) {
        Ok(metadata) => metadata.is_dir() && metadata.uid() == user.uid,
        Err(_) if make => make_folder(path, false, user).is_ok(),
        Err(_) => path
            .parent()
            .is_some_and(|parent| rustix::fs::access(parent, rustix::fs::Access::WRITE_OK).is_ok()),
    }
}

/// A Trash folder with its `files` and `info`, the user's only (0700); `whole`: the folders above too.
/// Each folder made is the user's (given to them when root makes it).
fn make_folder(path: &Path, whole: bool, user: User) -> io::Result<()> {
    if whole {
        let missing: Vec<&Path> = (path.ancestors())
            .take_while(|folder| fs::symlink_metadata(folder).is_err())
            .collect();
        for folder in missing.into_iter().rev() {
            make_one(folder, user)?;
        }
    }
    make_one(path, user)?;
    make_one(&path.join("files"), user)?;
    make_one(&path.join("info"), user)
}

/// One folder, the user's only; one there already is left as it is. Either way it must be a folder of
/// the user's then, not a link planted meanwhile (stage review R7L.14, finding 4: what root makes in it
/// would have gone where the link led).
fn make_one(path: &Path, user: User) -> io::Result<()> {
    match DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => user.give(path)?,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && metadata.uid() == user.uid => Ok(()),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is not a folder of the user's own", path.display()),
        )),
        Err(error) => Err(error),
    }
}

impl Trash {
    /// The object under a name of its own in `files`, its `.trashinfo` written first (the
    /// specification's order: an info file without its object is the one a desktop drops).
    fn put(&self, object: &Path) -> io::Result<()> {
        make_folder(&self.folder, self.top.is_none(), self.user)?;
        let name = kept_name(object.file_name().unwrap_or_default());
        let info = self.info_text(object);
        loop {
            let (kept, info_file) = self.claim_name(&name, info.as_bytes())?;
            // Never over what another program put there since (review of S7.6h: `rename` replaced it).
            match move_no_replace(object, &kept) {
                Ok(()) => return Ok(()),
                Err(error) => {
                    let _ = fs::remove_file(&info_file);
                    if error.kind() != io::ErrorKind::AlreadyExists {
                        return Err(error);
                    }
                }
            }
        }
    }

    /// The first of `name`, `name.2`, `name.3`, ... free in `files` whose info file this call made.
    fn claim_name(&self, name: &OsStr, info: &[u8]) -> io::Result<(PathBuf, PathBuf)> {
        for number in 1_u32.. {
            let mut taken = name.to_os_string();
            if number > 1 {
                taken.push(format!(".{number}"));
            }
            let kept = self.folder.join("files").join(&taken);
            if fs::symlink_metadata(&kept).is_ok() {
                continue;
            }
            let mut file_name = taken;
            file_name.push(".trashinfo");
            let info_file = self.folder.join("info").join(file_name);
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&info_file)
            {
                Ok(mut file) => {
                    self.user
                        .give(&info_file)
                        .and_then(|()| file.write_all(info))
                        .inspect_err(|_| {
                            let _ = fs::remove_file(&info_file);
                        })?;
                    return Ok((kept, info_file));
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other(
            crate::lang::msg!(TrashNoFreeName, "no free name in the Trash").text(),
        ))
    }

    /// The `.trashinfo`: where the object was (relative to the top folder in a top folder's Trash) and
    /// when it was deleted, in local time.
    fn info_text(&self, object: &Path) -> String {
        let place = match &self.top {
            Some(top) => object.strip_prefix(top).unwrap_or(object),
            None => object,
        };
        let date = crate::platform::locale::local_time(std::time::SystemTime::now()).map_or_else(
            String::new,
            |time| {
                format!(
                    "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                    time.year, time.month, time.day, time.hour, time.minute, time.second
                )
            },
        );
        format!(
            "[Trash Info]\nPath={}\nDeletionDate={date}\n",
            escaped(place.as_os_str())
        )
    }
}

/// `rename` that fails rather than replace (`RENAME_NOREPLACE`; a file system without it gets a look
/// first and the plain call), in both folders as root goes along their paths (review C3).
fn move_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    super::copy::move_file(from, to, false)
}

/// The name a Trash keeps an object under: its own, cut (on a character's end) so that a number and
/// `.trashinfo` still fit the system's names (review of S7.6h: long names could not go).
fn kept_name(name: &OsStr) -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;
    let bytes = name.as_bytes();
    if bytes.len() <= KEPT_NAME_MAX {
        return name.to_os_string();
    }
    let mut end = KEPT_NAME_MAX;
    if let Ok(text) = std::str::from_utf8(bytes) {
        while !text.is_char_boundary(end) {
            end -= 1;
        }
    }
    std::ffi::OsString::from_vec(bytes[..end].to_vec())
}

/// A path as the specification keeps it: URI escaping of every byte but the unreserved ones and `/`.
fn escaped(path: &OsStr) -> String {
    let mut text = String::new();
    for &byte in path.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                text.push(char::from(byte));
            }
            _ => text.push_str(&format!("%{byte:02X}")),
        }
    }
    text
}

/// The path a `.trashinfo` names, back from its escaping (for the tests and the panel's restore later).
#[cfg(test)]
fn unescaped(text: &str) -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;
    let bytes = text.as_bytes();
    let mut path = Vec::new();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|hex| std::str::from_utf8(hex).ok());
        match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            Some(decoded) if byte == b'%' => {
                path.push(decoded);
                at += 3;
            }
            _ => {
                path.push(byte);
                at += 1;
            }
        }
    }
    std::ffi::OsString::from_vec(path)
}

#[cfg(test)]
#[path = "trash_tests.rs"]
mod tests;
