//! A 7-Zip library loaded by the system's loader, and where arclite looks for one: Windows' `LoadLibrary`
//! with 7-Zip's registry key and the search path; Linux's `dlopen` with far2l's folders (ADR-0022 addendum
//! S7.5e).

use std::ffi::CStr;
use std::path::{Path, PathBuf};

/// An export as the system gives it.
pub(super) type Proc = Option<unsafe extern "system" fn() -> isize>;

#[cfg(windows)]
mod os {
    use super::{CStr, Path, PathBuf, Proc};
    use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    /// The libraries' extension in a folder arclite reads.
    pub const EXTENSION: &str = "dll";

    /// 7-Zip's main library, the one whose code pages arclite patches.
    pub const LIBRARY: &str = "7z.dll";

    /// One library loaded, freed when dropped.
    pub struct Handle(HMODULE);

    impl Handle {
        /// The system's handle.
        pub fn raw(&self) -> HMODULE {
            self.0
        }

        pub fn open(path: &Path) -> Option<Self> {
            let wide: Vec<u16> = (path.as_os_str().to_string_lossy().encode_utf16())
                .chain([0])
                .collect();
            // SAFETY: a NUL-terminated path; the handle is freed by `Handle`.
            let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
            // Made only for a handle: a null one would be freed when dropped.
            (!handle.is_null()).then(|| Self(handle))
        }

        pub fn export(&self, name: &CStr) -> Proc {
            // SAFETY: a loaded library's handle; a NUL-terminated name.
            unsafe { GetProcAddress(self.0, name.as_ptr().cast()) }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle `LoadLibraryW` gave, freed once; nothing of it is used after.
            unsafe { FreeLibrary(self.0) };
        }
    }

    /// The version of the library's file (its `VS_FIXEDFILEINFO`).
    pub fn file_version(path: &Path) -> Option<u64> {
        crate::system::fixed_version(path)
    }

    /// The folder 7-Zip's setup wrote (`Software\7-Zip`'s `Path`): the user's, else the machine's; an
    /// empty value is none (arclite's `query_str_nt` then the machine's key).
    pub fn seven_zip_path() -> Option<String> {
        crate::system::registry_texts(r"Software\7-Zip", Some("Path"))
            .into_iter()
            .find(|path| !path.is_empty())
    }

    /// `name` on the search path (arclite's `search_path`: `SearchPathW` with no path of its own).
    pub fn search_path(name: &str) -> Option<PathBuf> {
        use windows_sys::Win32::Storage::FileSystem::SearchPathW;
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let mut buffer = vec![0u16; 260];
        for _ in 0..2 {
            let capacity = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
            // SAFETY: the name is NUL-terminated; the buffer holds `capacity` units.
            let size = unsafe {
                SearchPathW(
                    std::ptr::null(),
                    wide.as_ptr(),
                    std::ptr::null(),
                    capacity,
                    buffer.as_mut_ptr(),
                    std::ptr::null_mut(),
                )
            } as usize;
            if size == 0 {
                return None;
            }
            if size < buffer.len() {
                return Some(PathBuf::from(String::from_utf16_lossy(&buffer[..size])));
            }
            buffer = vec![0u16; size];
        }
        None
    }
}

#[cfg(not(windows))]
mod os {
    use super::{CStr, Path, PathBuf, Proc};
    use std::os::unix::ffi::OsStrExt;

    /// The libraries' extension in a folder far2l reads (`*7z*.so`).
    pub const EXTENSION: &str = "so";

    /// 7-Zip's main library.
    pub const LIBRARY: &str = "7z.so";

    /// far2l's folders for `7z.so` when the plugin's has none (`ArcAPI::load`'s `search_paths`), the
    /// first with one taken.
    pub const SYSTEM_FOLDERS: [&str; 18] = [
        "/usr/lib/7zip/",
        "/usr/local/lib/7zip/",
        "/usr/lib/p7zip/",
        "/usr/local/lib/p7zip/",
        "/usr/libexec/7zip/",
        "/usr/libexec/p7zip/",
        "/usr/libexec/",
        "/usr/lib64/7zip/",
        "/usr/local/lib64/7zip/",
        "/usr/lib64/p7zip/",
        "/usr/local/lib64/p7zip/",
        "/usr/lib32/7zip/",
        "/usr/local/lib32/7zip/",
        "/usr/lib32/p7zip/",
        "/usr/local/lib32/p7zip/",
        "/usr/lib64/",
        "/usr/lib/",
        "/usr/lib32/",
    ];

    /// One library loaded, freed when dropped.
    pub struct Handle(*mut std::ffi::c_void);

    impl Handle {
        /// The system's handle.
        pub fn raw(&self) -> *mut std::ffi::c_void {
            self.0
        }

        pub fn open(path: &Path) -> Option<Self> {
            let name = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
            // SAFETY: a NUL-terminated path; far2l's `RTLD_LAZY` (a library of another 7-Zip's needs
            // may lack what it never calls); the handle is closed by `Handle`.
            let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
            // Made only for a handle: `dlclose` of a null one, as it is dropped, crashes the loader.
            (!handle.is_null()).then(|| Self(handle))
        }

        pub fn export(&self, name: &CStr) -> Proc {
            // SAFETY: a loaded library's handle; a NUL-terminated name.
            let address = unsafe { libc::dlsym(self.0, name.as_ptr()) };
            // SAFETY: a function's address or null, as the system's `FARPROC` holds one.
            unsafe { std::mem::transmute::<*mut std::ffi::c_void, Proc>(address) }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle `dlopen` gave, closed once; nothing of it is used after.
            unsafe { libc::dlclose(self.0) };
        }
    }

    /// The version of a library's file: none on Unix (the library tells its own, `GetModuleProp`).
    pub fn file_version(_path: &Path) -> Option<u64> {
        None
    }

    /// The folders far2l looks in after the plugin's, the first holding a library.
    pub fn system_folders() -> impl Iterator<Item = PathBuf> {
        SYSTEM_FOLDERS.iter().map(PathBuf::from)
    }
}

pub(super) use os::*;
