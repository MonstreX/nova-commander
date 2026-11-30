//! Users and groups by number and by name, through the C library (`getpwuid_r` and the like: ADR-0029),
//! so that every source the system is set up with (`/etc/passwd`, LDAP, systemd's) answers, as far2l's
//! `fileowner.cpp` asks.

use std::ffi::{CStr, CString, c_char, c_int};
use std::ptr::null_mut;
use std::sync::Mutex;

use crate::platform::files::Accounts;

/// The longest buffer an entry is given (the C library asks for more with `ERANGE`).
const MOST: usize = 1 << 20;

/// One reentrant lookup: `call` fills the entry from a buffer, which grows while it is too small; the
/// entry and the buffer its strings point into, or `None` when there is no such entry.
fn lookup<T>(
    mut call: impl FnMut(&mut T, &mut [c_char], &mut *mut T) -> c_int,
) -> Option<(T, Vec<c_char>)> {
    let mut buffer: Vec<c_char> = vec![0; 1024];
    loop {
        // SAFETY: `passwd` and `group` are plain data for which all zeroes is valid (null pointers).
        let mut entry: T = unsafe { std::mem::zeroed() };
        let mut found: *mut T = null_mut();
        let code = call(&mut entry, &mut buffer, &mut found);
        if code == libc::ERANGE && buffer.len() < MOST {
            buffer.resize(buffer.len() * 2, 0);
            continue;
        }
        return (code == 0 && !found.is_null()).then_some((entry, buffer));
    }
}

/// The text of a name the C library gave, valid while the buffer it points into is.
fn text_of(name: *const c_char) -> Option<String> {
    // SAFETY: the library's entry points at a NUL-terminated string in a buffer still alive here.
    (!name.is_null()).then(|| {
        unsafe { CStr::from_ptr(name) }
            .to_string_lossy()
            .into_owned()
    })
}

/// The names of a file's owner and group as the panels show them (a number for one without a name),
/// each number looked up once (a folder of thousands of files asks the same few).
pub(super) fn owner_names(uid: u32, gid: u32) -> (String, String) {
    use std::collections::HashMap;
    type Names = Mutex<Option<(HashMap<u32, String>, HashMap<u32, String>)>>;
    static NAMES: Names = Mutex::new(None);
    let mut names = NAMES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (users, groups) = names.get_or_insert_with(Default::default);
    let user = (users.entry(uid))
        .or_insert_with(|| user_name(uid).unwrap_or_else(|| uid.to_string()))
        .clone();
    let group = (groups.entry(gid))
        .or_insert_with(|| group_name(gid).unwrap_or_else(|| gid.to_string()))
        .clone();
    (user, group)
}

/// The name of the user with the number (`getpwuid_r`).
pub fn user_name(uid: u32) -> Option<String> {
    let (entry, _buffer) = lookup(|entry: &mut libc::passwd, buffer, found| {
        // SAFETY: every pointer refers to live memory of the size given for the call.
        unsafe { libc::getpwuid_r(uid, entry, buffer.as_mut_ptr(), buffer.len(), found) }
    })?;
    text_of(entry.pw_name)
}

/// The home folder and the group of the user with the number (`getpwuid_r`): where the helper puts
/// what that user deletes to the Trash (review A7).
pub(super) fn home_of(uid: u32) -> Option<(std::path::PathBuf, u32)> {
    use std::os::unix::ffi::OsStrExt;
    let (entry, _buffer) = lookup(|entry: &mut libc::passwd, buffer, found| {
        // SAFETY: every pointer refers to live memory of the size given for the call.
        unsafe { libc::getpwuid_r(uid, entry, buffer.as_mut_ptr(), buffer.len(), found) }
    })?;
    if entry.pw_dir.is_null() {
        return None;
    }
    // SAFETY: the library's entry points at a NUL-terminated string in a buffer still alive here.
    let home = unsafe { CStr::from_ptr(entry.pw_dir) }.to_bytes();
    let home = std::path::Path::new(std::ffi::OsStr::from_bytes(home));
    home.is_absolute()
        .then(|| (home.to_path_buf(), entry.pw_gid))
}

/// The name of the group with the number (`getgrgid_r`).
pub fn group_name(gid: u32) -> Option<String> {
    let (entry, _buffer) = lookup(|entry: &mut libc::group, buffer, found| {
        // SAFETY: every pointer refers to live memory of the size given for the call.
        unsafe { libc::getgrgid_r(gid, entry, buffer.as_mut_ptr(), buffer.len(), found) }
    })?;
    text_of(entry.gr_name)
}

/// The number of the user `name` names (`getpwnam_r`); a number that names no one is taken as it is.
pub fn user_id(name: &str) -> Option<u32> {
    let wanted = CString::new(name).ok()?;
    let by_name = lookup(|entry: &mut libc::passwd, buffer, found| {
        // SAFETY: `wanted` is NUL-terminated; every pointer refers to live memory of the size given.
        unsafe {
            libc::getpwnam_r(
                wanted.as_ptr(),
                entry,
                buffer.as_mut_ptr(),
                buffer.len(),
                found,
            )
        }
    });
    by_name
        .map(|(entry, _)| entry.pw_uid)
        .or_else(|| name.parse().ok())
}

/// The number of the group `name` names (`getgrnam_r`); a number that names none is taken as it is.
pub fn group_id(name: &str) -> Option<u32> {
    let wanted = CString::new(name).ok()?;
    let by_name = lookup(|entry: &mut libc::group, buffer, found| {
        // SAFETY: `wanted` is NUL-terminated; every pointer refers to live memory of the size given.
        unsafe {
            libc::getgrnam_r(
                wanted.as_ptr(),
                entry,
                buffer.as_mut_ptr(),
                buffer.len(),
                found,
            )
        }
    });
    by_name
        .map(|(entry, _)| entry.gr_gid)
        .or_else(|| name.parse().ok())
}

/// The C library's walks over every user and group (`getpwent`, `getgrent`) keep their place in the
/// library: one walk at a time.
static WALK: Mutex<()> = Mutex::new(());

/// Every user and group the system knows, as far2l's lists (`ListPwGrEnt`), sorted by name, each once.
pub fn accounts() -> Accounts {
    let _walk = WALK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut users = Vec::new();
    // SAFETY: the walk is the only one (`WALK`); each entry is read before the next call replaces it.
    unsafe {
        libc::setpwent();
        loop {
            let entry = libc::getpwent();
            if entry.is_null() {
                break;
            }
            if let Some(name) = text_of((*entry).pw_name) {
                users.push(((*entry).pw_uid, name));
            }
        }
        libc::endpwent();
    }
    let mut groups = Vec::new();
    // SAFETY: as above.
    unsafe {
        libc::setgrent();
        loop {
            let entry = libc::getgrent();
            if entry.is_null() {
                break;
            }
            if let Some(name) = text_of((*entry).gr_name) {
                groups.push(((*entry).gr_gid, name));
            }
        }
        libc::endgrent();
    }
    for list in [&mut users, &mut groups] {
        list.sort_by(|a, b| a.1.cmp(&b.1));
        list.dedup_by(|a, b| a.1 == b.1);
    }
    Accounts { users, groups }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_is_found_both_ways_and_a_number_stands_for_itself() {
        assert_eq!(user_name(0).as_deref(), Some("root"));
        assert_eq!(group_name(0).as_deref(), Some("root"));
        assert_eq!(user_id("root"), Some(0));
        assert_eq!(group_id("root"), Some(0));
        assert_eq!(user_id("4242"), Some(4242), "a number no one has");
        assert_eq!(user_id("no such user, surely"), None);
        assert_eq!(user_name(4_000_000_000), None);
    }

    #[test]
    fn the_lists_hold_root_once_and_are_sorted() {
        let accounts = accounts();
        for list in [&accounts.users, &accounts.groups] {
            assert_eq!(list.iter().filter(|(_, name)| name == "root").count(), 1);
            assert!(list.windows(2).all(|pair| pair[0].1 < pair[1].1));
        }
    }
}
