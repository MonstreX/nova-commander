//! A shared object loaded by its path (`dlopen`): its symbols bound at once (`RTLD_NOW`, so a missing one
//! fails the load, not a later call) and kept to itself (`RTLD_LOCAL`, so two plugins' names never meet).
//! What it needs is found as the system finds it (its `RUNPATH`, `LD_LIBRARY_PATH`, the cache): a
//! plugin built by Rust needs only the C library.

use std::ffi::{CStr, CString, c_void};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// A loaded library; dropping it unloads it.
#[derive(Debug)]
pub struct Library(*mut c_void);

impl Library {
    /// Loads the library at `path` (an absolute path: a name with no `/` would be searched for).
    pub fn open(path: &Path) -> io::Result<Self> {
        let name = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a NUL in the path"))?;
        // SAFETY: `name` is NUL-terminated and outlives the call.
        let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if handle.is_null() {
            return Err(io::Error::other(last_error()));
        }
        Ok(Self(handle))
    }

    /// The address of the function `name` exports; none when it exports no such name.
    pub fn symbol(&self, name: &str) -> Option<*const c_void> {
        let name = CString::new(name).ok()?;
        // SAFETY: the library is loaded while `self` lives; `name` is NUL-terminated.
        let address = unsafe { libc::dlsym(self.0, name.as_ptr()) };
        (!address.is_null()).then_some(address.cast_const())
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: the handle came from `dlopen` in `open` and is closed once, here.
        unsafe {
            libc::dlclose(self.0);
        }
    }
}

/// `dlerror`'s text of the last failure (the file not found, not a library, a symbol missing).
fn last_error() -> String {
    // SAFETY: `dlerror` returns null or a NUL-terminated text valid until the next `dl*` call of this
    // thread; it is copied at once.
    let text = unsafe { libc::dlerror() };
    if text.is_null() {
        return "the library could not be loaded".to_string();
    }
    // SAFETY: not null, NUL-terminated (above).
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The C library every process has loaded already.
    fn c_library() -> Library {
        [
            "/lib/x86_64-linux-gnu/libc.so.6",
            "/usr/lib/x86_64-linux-gnu/libc.so.6",
            "/lib64/libc.so.6",
        ]
        .iter()
        .find_map(|path| Library::open(Path::new(path)).ok())
        .expect("the C library")
    }

    #[test]
    fn a_system_library_is_loaded_and_its_functions_found() {
        let library = c_library();
        assert!(library.symbol("getpid").is_some());
        assert!(library.symbol("NoSuchFunctionHere").is_none());
        let error = Library::open(Path::new("/no/such/library.so")).unwrap_err();
        assert!(error.to_string().contains("/no/such/library.so"), "{error}");
    }

    #[test]
    fn a_name_with_a_nul_finds_nothing() {
        let library = c_library();
        assert!(library.symbol("getpid\0").is_none());
        assert!(library.symbol("get\0pid").is_none());
        assert!(library.symbol("").is_none());
        assert!(Library::open(Path::new("/lib/a\0b.so")).is_err());
    }

    #[test]
    fn a_file_that_is_no_library_is_refused_with_the_reason() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("libtext.so");
        std::fs::write(&path, "not an ELF file").unwrap();
        let error = Library::open(&path).unwrap_err();
        assert!(!error.to_string().is_empty());
    }
}
