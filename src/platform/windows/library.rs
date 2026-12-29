//! A DLL loaded by its path (`LoadLibraryExW`): its own folder searched first for what it needs, then the
//! system's (`LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS`), never the current
//! folder. A Windows 7 without the update KB2533623 refuses those flags: there FAR's
//! `LOAD_WITH_ALTERED_SEARCH_PATH`, the current folder left out for the call (ADR-0044).

use std::ffi::{CString, c_void};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
    LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW, SetDllDirectoryW,
};

/// A loaded library; dropping it unloads it.
#[derive(Debug)]
pub struct Library(HMODULE);

impl Library {
    /// Loads the library at `path` (an absolute path).
    pub fn open(path: &Path) -> io::Result<Self> {
        if super::newer::has_search_flags() {
            let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS;
            return Self::load(path, flags);
        }
        Self::open_old(path)
    }

    /// As a system without the search flags can.
    fn open_old(path: &Path) -> io::Result<Self> {
        // Without an absolute path the flag is undefined.
        if !path.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: a NUL-terminated empty name: the current folder is not searched.
        unsafe { SetDllDirectoryW([0].as_ptr()) };
        let loaded = Self::load(path, LOAD_WITH_ALTERED_SEARCH_PATH);
        // SAFETY: null puts the usual order back (the programs started here inherit it).
        unsafe { SetDllDirectoryW(std::ptr::null()) };
        loaded
    }

    fn load(path: &Path, flags: u32) -> io::Result<Self> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `wide` is NUL-terminated and outlives the call; no file handle is passed.
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), flags) };
        if module.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(module))
    }

    /// The address of the function `name` exports; none when it exports no such name.
    pub fn symbol(&self, name: &str) -> Option<*const c_void> {
        let name = CString::new(name).ok()?;
        // SAFETY: the module is loaded while `self` lives; `name` is NUL-terminated.
        let address = unsafe { GetProcAddress(self.0, name.as_ptr().cast()) };
        address.map(|function| function as *const c_void)
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: the module was loaded by `open` and is freed once, here.
        unsafe {
            FreeLibrary(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_library_is_loaded_and_its_functions_found() {
        let system = crate::platform::process::system_folder();
        let library = Library::open(&system.join("System32").join("kernel32.dll")).unwrap();
        assert!(library.symbol("GetTickCount").is_some());
        assert!(library.symbol("NoSuchFunctionHere").is_none());
        assert!(Library::open(Path::new(r"C:\no\such\library.dll")).is_err());
    }

    #[test]
    fn without_the_search_flags_a_library_is_loaded_too() {
        let system = crate::platform::process::system_folder();
        let path = system.join("System32").join("version.dll");
        let library = Library::open_old(&path).unwrap();
        assert!(library.symbol("GetFileVersionInfoW").is_some());
        let missing = Library::open_old(Path::new(r"C:\no\such\library.dll")).unwrap_err();
        // ERROR_MOD_NOT_FOUND: the load's own error, not one of what follows it.
        assert_eq!(missing.raw_os_error(), Some(126));
        let relative = Library::open_old(Path::new("version.dll")).unwrap_err();
        assert_eq!(relative.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn a_name_with_a_nul_finds_nothing() {
        let system = crate::platform::process::system_folder();
        let library = Library::open(&system.join("System32").join("kernel32.dll")).unwrap();
        assert!(library.symbol("GetTickCount\0").is_none());
        assert!(library.symbol("GetTick\0Count").is_none());
        assert!(library.symbol("").is_none());
    }
}
