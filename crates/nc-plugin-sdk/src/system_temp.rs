//! Temporary files and folders of a plugin, made the way the program makes its own (review R1v C6, E4):
//! new, under a name nobody can foresee (`<stem>-<pid>-<random>-<n>`), only their owner's (Unix 0600 /
//! 0700). A name another user made first in a shared temporary folder (Linux's `/tmp`) is never
//! written into or followed when it is a link; it gives way to the next.

use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// How many names are tried before giving up.
const TRIES: u32 = 100;

/// The next name `<stem>-<pid>-<random>-<n><extension>` in `folder`.
fn next_name(folder: &Path, stem: &str, extension: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    static RANDOM: OnceLock<u64> = OnceLock::new();
    let random = *RANDOM.get_or_init(|| {
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish()
            >> 32
    });
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!(
        "{stem}-{}-{random:x}-{number}{extension}",
        std::process::id()
    );
    folder.join(name)
}

/// A new file only its owner may read or write in the system's temporary folder, named
/// `<stem>-...<extension>` (the extension with its dot, or empty), opened for reading and writing.
pub fn temp_file(stem: &str, extension: &str) -> io::Result<(PathBuf, std::fs::File)> {
    temp_file_in(&std::env::temp_dir(), stem, extension)
}

/// [`temp_file`] in `folder`.
pub fn temp_file_in(
    folder: &Path,
    stem: &str,
    extension: &str,
) -> io::Result<(PathBuf, std::fs::File)> {
    for _ in 0..TRIES {
        let path = next_name(folder, stem, extension);
        match super::create_new_private(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary file name",
    ))
}

/// A new folder only its owner may enter (Unix 0700) in the system's temporary folder, named
/// `<stem>-...`.
pub fn temp_folder(stem: &str) -> io::Result<PathBuf> {
    let base = std::env::temp_dir();
    for _ in 0..TRIES {
        let path = next_name(&base, stem, "");
        match private_folder().create(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary folder name",
    ))
}

/// What makes a folder only its owner may enter (Unix 0700; Windows' takes the temporary folder's
/// rights, the user's own).
#[cfg(not(windows))]
fn private_folder() -> std::fs::DirBuilder {
    use std::os::unix::fs::DirBuilderExt;
    let mut builder = std::fs::DirBuilder::new();
    builder.mode(0o700);
    builder
}

#[cfg(windows)]
fn private_folder() -> std::fs::DirBuilder {
    std::fs::DirBuilder::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// New each time, never one there; only their owner's on Unix.
    #[test]
    fn temporary_files_and_folders_are_new_and_private() {
        let folder = temp_folder("nc-sdk-temp-test").unwrap();
        let (one, _) = temp_file_in(&folder, "nc-sdk-temp", ".txt").unwrap();
        let (two, _) = temp_file_in(&folder, "nc-sdk-temp", ".txt").unwrap();
        assert_ne!(one, two);
        assert!(one.extension().is_some_and(|extension| extension == "txt"));
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&folder), 0o700);
            assert_eq!(mode(&one), 0o600);
        }
        let (other, _) = temp_file("nc-sdk-temp", "").unwrap();
        std::fs::remove_file(other).unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }
}
