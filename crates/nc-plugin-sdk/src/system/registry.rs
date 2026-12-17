//! The registry as FAR's registry plugins read and write it (U13e, ADR-0041): a key opened in a view
//! (the 32-bit or the 64-bit registry), its subkeys with their times, its values with their types and
//! bytes; values set and deleted, keys made, renamed and deleted whole, a symbolic link never followed.

use std::io;
use std::ptr::{null, null_mut};
use std::time::{Duration, SystemTime};

use windows_sys::Wdk::System::Registry::{KeyNameInformation, NtQueryKey};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, FILETIME,
    STATUS_BUFFER_OVERFLOW, STATUS_BUFFER_TOO_SMALL, STATUS_SUCCESS,
};
use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_CONFIG, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    HKEY_USERS, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY, KEY_WRITE, REG_OPTION_NON_VOLATILE,
    REG_OPTION_OPEN_LINK, RegCloseKey, RegCreateKeyExW, RegDeleteKeyExW, RegDeleteValueW,
    RegEnumKeyExW, RegEnumValueW, RegOpenCurrentUser, RegOpenKeyExW, RegQueryInfoKeyW,
    RegQueryValueExW, RegRenameKey, RegSetValueExW,
};

/// A value's types (the system's `REG_*`).
pub mod kinds {
    pub const NONE: u32 = 0;
    pub const SZ: u32 = 1;
    pub const EXPAND_SZ: u32 = 2;
    pub const BINARY: u32 = 3;
    pub const DWORD: u32 = 4;
    pub const DWORD_BIG_ENDIAN: u32 = 5;
    pub const LINK: u32 = 6;
    pub const MULTI_SZ: u32 = 7;
    pub const RESOURCE_LIST: u32 = 8;
    pub const FULL_RESOURCE_DESCRIPTOR: u32 = 9;
    pub const RESOURCE_REQUIREMENTS_LIST: u32 = 10;
    pub const QWORD: u32 = 11;
}

/// The registry's root keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Root {
    ClassesRoot,
    CurrentUser,
    LocalMachine,
    Users,
    CurrentConfig,
}

impl Root {
    pub const ALL: [Root; 5] = [
        Root::ClassesRoot,
        Root::CurrentUser,
        Root::LocalMachine,
        Root::Users,
        Root::CurrentConfig,
    ];

    /// Its full name, `HKEY_CURRENT_USER`.
    pub fn name(self) -> &'static str {
        match self {
            Root::ClassesRoot => "HKEY_CLASSES_ROOT",
            Root::CurrentUser => "HKEY_CURRENT_USER",
            Root::LocalMachine => "HKEY_LOCAL_MACHINE",
            Root::Users => "HKEY_USERS",
            Root::CurrentConfig => "HKEY_CURRENT_CONFIG",
        }
    }

    /// Its short name, `HKCU`.
    pub fn short(self) -> &'static str {
        match self {
            Root::ClassesRoot => "HKCR",
            Root::CurrentUser => "HKCU",
            Root::LocalMachine => "HKLM",
            Root::Users => "HKU",
            Root::CurrentConfig => "HKCC",
        }
    }

    /// The root a name names, its full or short name in any case.
    pub fn parse(name: &str) -> Option<Root> {
        (Root::ALL.into_iter()).find(|root| {
            root.name().eq_ignore_ascii_case(name) || root.short().eq_ignore_ascii_case(name)
        })
    }

    fn handle(self) -> HKEY {
        match self {
            Root::ClassesRoot => HKEY_CLASSES_ROOT,
            Root::CurrentUser => HKEY_CURRENT_USER,
            Root::LocalMachine => HKEY_LOCAL_MACHINE,
            Root::Users => HKEY_USERS,
            Root::CurrentConfig => HKEY_CURRENT_CONFIG,
        }
    }
}

/// Which registry a 64-bit system's key is read in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum View {
    /// The program's own (64-bit on a 64-bit system).
    #[default]
    Native,
    Bits32,
    Bits64,
}

impl View {
    fn flag(self) -> u32 {
        match self {
            View::Native => 0,
            View::Bits32 => KEY_WOW64_32KEY,
            View::Bits64 => KEY_WOW64_64KEY,
        }
    }
}

/// A subkey as its key lists it. A name no text holds (the system's own calls can make one: a NUL in it,
/// half a character) has a NUL in it here, and every call refuses it: cut there it would be another's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubKey {
    pub name: String,
    pub written: Option<SystemTime>,
}

/// A value: its name (empty: the key's default value), type and bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Value {
    pub name: String,
    pub kind: u32,
    pub data: Vec<u8>,
}

/// An open key, closed when dropped.
#[derive(Debug)]
pub struct Key {
    handle: HKEY,
    view: View,
}

// SAFETY: a registry key's handle may be used and closed on any thread.
unsafe impl Send for Key {}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle is the key this owns, closed once.
        unsafe { RegCloseKey(self.handle) };
    }
}

/// A name for the system, which reads it up to its NUL: one with a NUL of its own is refused.
fn wide(text: &str) -> io::Result<Vec<u16>> {
    match text.contains('\0') {
        true => Err(io::ErrorKind::InvalidFilename.into()),
        false => Ok(text.encode_utf16().chain([0]).collect()),
    }
}

/// A name the system gave, with a NUL in it when the text is not that name ([`SubKey`]).
fn name_of(units: &[u16]) -> String {
    String::from_utf16(units).unwrap_or_else(|_| format!("{}\0", String::from_utf16_lossy(units)))
}

/// Whether two names are one to the registry, which keeps their case and does not tell by it.
pub fn same_name(one: &str, other: &str) -> bool {
    let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    let (one, other) = (units(one), units(other));
    let length = |units: &[u16]| i32::try_from(units.len()).unwrap_or(i32::MAX);
    if one.is_empty() || other.is_empty() {
        return one.len() == other.len();
    }
    // SAFETY: both texts hold the lengths given.
    let order = unsafe {
        CompareStringOrdinal(
            one.as_ptr(),
            length(&one),
            other.as_ptr(),
            length(&other),
            1,
        )
    };
    order == CSTR_EQUAL
}

/// The system's own path of a key (`\REGISTRY\USER\S-1-5-...`) as a root and a path under it.
fn root_of(path: &str) -> Option<(Root, String)> {
    let mut parts = path.strip_prefix('\\')?.splitn(3, '\\');
    if !parts.next()?.eq_ignore_ascii_case("REGISTRY") {
        return None;
    }
    let root = match parts.next()? {
        hive if hive.eq_ignore_ascii_case("MACHINE") => Root::LocalMachine,
        hive if hive.eq_ignore_ascii_case("USER") => Root::Users,
        _ => return None,
    };
    Some((root, parts.next().unwrap_or("").to_string()))
}

fn checked(code: u32) -> io::Result<()> {
    match code {
        ERROR_SUCCESS => Ok(()),
        code => Err(io::Error::from_raw_os_error(
            i32::try_from(code).unwrap_or(i32::MAX),
        )),
    }
}

fn time(written: FILETIME) -> Option<SystemTime> {
    let ticks = (u64::from(written.dwHighDateTime) << 32) | u64::from(written.dwLowDateTime);
    // 100 ns ticks from 1601 to 1970.
    let since_unix = ticks.checked_sub(116_444_736_000_000_000)?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_nanos(since_unix.saturating_mul(100)))
}

/// The key `path` under the open key `handle` in `view`, for `access` with the system's `options`.
fn open_under(
    handle: HKEY,
    path: &str,
    view: View,
    (access, options): (u32, u32),
) -> io::Result<Key> {
    let name = wide(path)?;
    let mut opened: HKEY = null_mut();
    // SAFETY: the name is NUL-terminated; the handle's place lives through the call.
    let code = unsafe {
        RegOpenKeyExW(
            handle,
            name.as_ptr(),
            options,
            access | view.flag(),
            &raw mut opened,
        )
    };
    checked(code)?;
    Ok(Key {
        handle: opened,
        view,
    })
}

impl Key {
    /// The key `path` (`\`-separated, empty: the root) under `root` in `view`; `write` for changes.
    pub fn open(root: Root, path: &str, view: View, write: bool) -> io::Result<Key> {
        let access = if write {
            KEY_READ | KEY_WRITE
        } else {
            KEY_READ
        };
        open_under(root.handle(), path, view, (access, 0))
    }

    /// The subkey `name` for reading, a symbolic link itself and not the key it points to.
    fn open_itself(&self, name: &str) -> io::Result<Key> {
        open_under(
            self.handle,
            name,
            self.view,
            (KEY_READ, REG_OPTION_OPEN_LINK),
        )
    }

    /// Whether the subkey `name` is a symbolic link to another key (`CurrentControlSet`).
    pub fn is_link(&self, name: &str) -> io::Result<bool> {
        self.open_itself(name)?.is_a_link()
    }

    /// Whether this key, opened itself, is a symbolic link.
    fn is_a_link(&self) -> io::Result<bool> {
        let target = self.value("SymbolicLinkValue")?;
        Ok(target.is_some_and(|value| value.kind == kinds::LINK))
    }

    /// The key `path` under `root` made (or opened when it is there) for changes.
    pub fn create(root: Root, path: &str, view: View) -> io::Result<Key> {
        let name = wide(path)?;
        let mut handle: HKEY = null_mut();
        // SAFETY: the name is NUL-terminated; no class, no security attributes; the handle's place
        // lives through the call.
        let code = unsafe {
            RegCreateKeyExW(
                root.handle(),
                name.as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE | view.flag(),
                null(),
                &raw mut handle,
                null_mut(),
            )
        };
        checked(code)?;
        Ok(Key { handle, view })
    }

    /// The user's own key of `HKEY_USERS`, `HKEY_CURRENT_USER` itself.
    pub fn of_current_user() -> io::Result<Key> {
        let mut handle: HKEY = null_mut();
        // SAFETY: the handle's place lives through the call.
        checked(unsafe { RegOpenCurrentUser(KEY_READ, &raw mut handle) })?;
        let view = View::Native;
        Ok(Key { handle, view })
    }

    /// Where the key really is, whatever it was opened by: `HKEY_CURRENT_USER`, the 32-bit view and the
    /// symbolic links are only other ways to it. Not for a root opened by itself (no key of its own).
    pub fn real(&self) -> io::Result<(Root, String)> {
        let mut buffer = vec![0u32; 256];
        loop {
            let room = u32::try_from(buffer.len() * 4).unwrap_or(u32::MAX);
            let mut length = 0u32;
            // SAFETY: the buffer holds `room` bytes, aligned for the length it starts with.
            let status = unsafe {
                NtQueryKey(
                    self.handle,
                    KeyNameInformation,
                    buffer.as_mut_ptr().cast(),
                    room,
                    &raw mut length,
                )
            };
            match status {
                STATUS_SUCCESS => break,
                STATUS_BUFFER_OVERFLOW | STATUS_BUFFER_TOO_SMALL if length > room => {
                    buffer.resize(usize::try_from(length).unwrap_or(0) / 4 + 1, 0);
                }
                _ => return Err(io::Error::other("the key tells no place of its own")),
            }
        }
        // KEY_NAME_INFORMATION: the name's length in bytes, then the name.
        let length = usize::try_from(buffer[0]).unwrap_or(0) / 2;
        let units = buffer[1..].iter().flat_map(|pair| {
            let [a, b, c, d] = pair.to_le_bytes();
            [u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])]
        });
        let units: Vec<u16> = units.take(length).collect();
        let odd = || io::Error::from(io::ErrorKind::InvalidFilename);
        root_of(&String::from_utf16(&units).map_err(|_| odd())?).ok_or_else(odd)
    }

    /// The key's longest subkey name, value name and value data, and its time.
    fn info(&self) -> io::Result<(usize, usize, usize, Option<SystemTime>)> {
        let (mut key_name, mut value_name, mut value_data) = (0u32, 0u32, 0u32);
        let mut written = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        // SAFETY: the places asked for live through the call; the rest are null.
        let code = unsafe {
            RegQueryInfoKeyW(
                self.handle,
                null_mut(),
                null_mut(),
                null(),
                null_mut(),
                &raw mut key_name,
                null_mut(),
                null_mut(),
                &raw mut value_name,
                &raw mut value_data,
                null_mut(),
                &raw mut written,
            )
        };
        checked(code)?;
        let size = |count: u32| usize::try_from(count).unwrap_or(usize::MAX);
        Ok((
            size(key_name),
            size(value_name),
            size(value_data),
            time(written),
        ))
    }

    /// When the key was last written.
    pub fn written(&self) -> io::Result<Option<SystemTime>> {
        Ok(self.info()?.3)
    }

    /// Its subkeys in the registry's order.
    pub fn subkeys(&self) -> io::Result<Vec<SubKey>> {
        let (longest, ..) = self.info()?;
        let mut name = vec![0u16; longest + 2];
        let mut found = Vec::new();
        let mut index = 0u32;
        loop {
            let mut length = u32::try_from(name.len()).unwrap_or(u32::MAX);
            let mut written = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            // SAFETY: the name's buffer holds `length` characters; the time's place lives through the
            // call; no class asked for.
            let code = unsafe {
                RegEnumKeyExW(
                    self.handle,
                    index,
                    name.as_mut_ptr(),
                    &raw mut length,
                    null(),
                    null_mut(),
                    null_mut(),
                    &raw mut written,
                )
            };
            match code {
                ERROR_NO_MORE_ITEMS => break,
                ERROR_MORE_DATA => {
                    // A longer name came meanwhile: room for it, the same index again.
                    name.resize(name.len() * 2, 0);
                    continue;
                }
                code => checked(code)?,
            }
            let length = usize::try_from(length).unwrap_or(0).min(name.len());
            found.push(SubKey {
                name: name_of(&name[..length]),
                written: time(written),
            });
            index += 1;
        }
        Ok(found)
    }

    /// Its values in the registry's order.
    pub fn values(&self) -> io::Result<Vec<Value>> {
        let (_, longest_name, longest_data, _) = self.info()?;
        let mut name = vec![0u16; longest_name + 2];
        let mut data = vec![0u8; longest_data.max(1)];
        let mut found = Vec::new();
        let mut index = 0u32;
        loop {
            let mut name_length = u32::try_from(name.len()).unwrap_or(u32::MAX);
            let mut data_length = u32::try_from(data.len()).unwrap_or(u32::MAX);
            let mut kind = 0u32;
            // SAFETY: the buffers hold the lengths given; the places live through the call.
            let code = unsafe {
                RegEnumValueW(
                    self.handle,
                    index,
                    name.as_mut_ptr(),
                    &raw mut name_length,
                    null(),
                    &raw mut kind,
                    data.as_mut_ptr(),
                    &raw mut data_length,
                )
            };
            match code {
                ERROR_NO_MORE_ITEMS => break,
                ERROR_MORE_DATA => {
                    // Grown meanwhile: room for it, the same index again.
                    name.resize(name.len() * 2, 0);
                    let wanted = usize::try_from(data_length).unwrap_or(0);
                    data.resize(wanted.max(data.len() * 2), 0);
                    continue;
                }
                code => checked(code)?,
            }
            let name_length = usize::try_from(name_length).unwrap_or(0).min(name.len());
            let data_length = usize::try_from(data_length).unwrap_or(0).min(data.len());
            found.push(Value {
                name: name_of(&name[..name_length]),
                kind,
                data: data[..data_length].to_vec(),
            });
            index += 1;
        }
        Ok(found)
    }

    /// The value `name` (empty: the default value); none when it is not there.
    pub fn value(&self, name: &str) -> io::Result<Option<Value>> {
        let wide_name = wide(name)?;
        let mut data = vec![0u8; 256];
        loop {
            let mut length = u32::try_from(data.len()).unwrap_or(u32::MAX);
            let mut kind = 0u32;
            // SAFETY: the name is NUL-terminated; the buffer holds `length` bytes; the places live
            // through the call.
            let code = unsafe {
                RegQueryValueExW(
                    self.handle,
                    wide_name.as_ptr(),
                    null(),
                    &raw mut kind,
                    data.as_mut_ptr(),
                    &raw mut length,
                )
            };
            match code {
                ERROR_FILE_NOT_FOUND => return Ok(None),
                ERROR_MORE_DATA => {
                    let wanted = usize::try_from(length).unwrap_or(0);
                    data.resize(wanted.max(data.len() * 2), 0);
                }
                code => {
                    checked(code)?;
                    data.truncate(usize::try_from(length).unwrap_or(0));
                    return Ok(Some(Value {
                        name: name.to_string(),
                        kind,
                        data,
                    }));
                }
            }
        }
    }

    /// The value `name` set to `data` of type `kind`.
    pub fn set(&self, name: &str, kind: u32, data: &[u8]) -> io::Result<()> {
        let wide_name = wide(name)?;
        let length = u32::try_from(data.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "the value is too big"))?;
        // SAFETY: the name is NUL-terminated; the data holds `length` bytes.
        let code = unsafe {
            RegSetValueExW(
                self.handle,
                wide_name.as_ptr(),
                0,
                kind,
                data.as_ptr(),
                length,
            )
        };
        checked(code)
    }

    /// The value `name` deleted.
    pub fn delete_value(&self, name: &str) -> io::Result<()> {
        let wide_name = wide(name)?;
        // SAFETY: the name is NUL-terminated.
        checked(unsafe { RegDeleteValueW(self.handle, wide_name.as_ptr()) })
    }

    /// The subkey `name` deleted with all under it, key by key; a symbolic link in it is never gone
    /// through (it ends the work: what it points to is elsewhere). `stop` is asked before each key,
    /// `gone` counts the keys deleted. A key under it another program deleted meanwhile is gone too.
    pub fn delete_tree(
        &self,
        name: &str,
        stop: &mut dyn FnMut(&str) -> bool,
        gone: &mut u64,
    ) -> io::Result<()> {
        // Never empty: the key's own content would go.
        if name.is_empty() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if stop(name) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        {
            let key = self.open_itself(name)?;
            if key.is_a_link()? {
                return Err(io::ErrorKind::Unsupported.into());
            }
            for child in key.subkeys()? {
                match key.delete_tree(&child.name, stop, gone) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    result => result?,
                }
            }
        }
        let wide_name = wide(name)?;
        // SAFETY: the name is NUL-terminated.
        checked(unsafe { RegDeleteKeyExW(self.handle, wide_name.as_ptr(), self.view.flag(), 0) })?;
        *gone += 1;
        Ok(())
    }

    /// The subkey `from` renamed `to`. The call knows no view: a subkey that is elsewhere in this key's
    /// view is not the one it renames.
    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        let (from, to) = (wide(from)?, wide(to)?);
        // SAFETY: both names are NUL-terminated.
        checked(unsafe { RegRenameKey(self.handle, from.as_ptr(), to.as_ptr()) })
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
