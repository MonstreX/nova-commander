//! Folders of the program's own for what it writes for a while (review of the Linux implementation B7,
//! A6): each made new and its user's only, so that no other user can have made it first and put links or
//! scripts of theirs in it (Unix' shared `/tmp`).

use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// How many names taken are passed over before giving up.
const TRIES: u32 = 10_000;

/// A new folder `<stem>-<process>-<number>` in `base`, made now and its user's only (Unix 0700; Windows'
/// temporary folder is the user's already): never one there already, whoever made it; a name taken is
/// passed over. The numbers start at a random one, hard to guess.
pub fn new_private_folder(base: &Path, stem: &str) -> io::Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    static START: OnceLock<u64> = OnceLock::new();
    let start = *START.get_or_init(|| {
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish()
            >> 32
    });
    for _ in 0..TRIES {
        let number = start + NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = base.join(format!("{stem}-{}-{number}", std::process::id()));
        match make_private(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        crate::lang::msg!(FilesNoFreeFolderName, "No free name for a folder in {0}")
            .fill(&[&base.display()]),
    ))
}

/// The folders [`new_private_folder`] made in `base` as `stem` for a process that ended without removing
/// them (a crash, a kill), removed: the user's own folders only, never a link. Linux only, where a
/// process is asked by `kill(pid, 0)`; elsewhere nothing.
pub fn remove_dead_private_folders(base: &Path, stem: &str) {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let me = rustix::process::geteuid().as_raw();
        let Ok(entries) = std::fs::read_dir(base) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(pid) = name.to_str().and_then(|name| maker_of(name, stem)) else {
                continue;
            };
            // `DirEntry::metadata` does not follow a link.
            let ours = entry
                .metadata()
                .is_ok_and(|meta| meta.is_dir() && meta.uid() == me);
            if ours && pid != std::process::id() && !crate::platform::process::process_alive(pid) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (base, stem);
}

/// The process of a folder named `<stem>-<process>-<number>`.
#[cfg(any(target_os = "linux", test))]
fn maker_of(name: &str, stem: &str) -> Option<u32> {
    let (pid, number) = name
        .strip_prefix(stem)?
        .strip_prefix('-')?
        .split_once('-')?;
    number.parse::<u64>().ok()?;
    pid.parse().ok()
}

/// `folder` made, its user's only; an error when it is there already.
fn make_private(folder: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(folder)
    }
    #[cfg(windows)]
    {
        std::fs::create_dir(folder)
    }
}

/// The folder for short-lived files no one else may see: on Unix `$XDG_RUNTIME_DIR` (the user's, in
/// memory, gone at logout) when it is the user's own, else the temporary folder.
pub fn runtime_folder() -> PathBuf {
    #[cfg(unix)]
    {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        if let Some(folder) = runtime.filter(|folder| folder.is_absolute() && is_own(folder, 0o077))
        {
            return folder;
        }
    }
    std::env::temp_dir()
}

/// Whether `folder` is a folder (not a link to one) of the user's that nobody else may do the `shut`
/// mode bits of.
#[cfg(unix)]
pub fn is_own(folder: &Path, shut: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(folder).is_ok_and(|metadata| {
        metadata.is_dir()
            && metadata.uid() == rustix::process::geteuid().as_raw()
            && metadata.mode() & shut == 0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_made_new_and_one_there_is_passed_over() {
        let temp = tempfile::tempdir().unwrap();
        let first = new_private_folder(temp.path(), "nc-test").unwrap();
        let name = first.file_name().unwrap().to_string_lossy().into_owned();
        let (stem, number) = name.rsplit_once('-').unwrap();
        let number: u64 = number.parse().unwrap();
        let taken = temp.path().join(format!("{stem}-{}", number + 1));
        std::fs::create_dir(&taken).unwrap();
        std::fs::write(taken.join("theirs"), "kept").unwrap();
        let next = new_private_folder(temp.path(), "nc-test").unwrap();
        assert_ne!(next, taken);
        assert_eq!(std::fs::read_dir(&next).unwrap().count(), 0, "made new");
        assert_eq!(
            std::fs::read_to_string(taken.join("theirs")).unwrap(),
            "kept"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert!(is_own(&next, 0o077));
            let mode = std::fs::metadata(&next).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        assert!(runtime_folder().is_dir());
    }

    #[test]
    fn a_folders_process_is_read_from_its_name() {
        assert_eq!(maker_of("nc-shell-42-7", "nc-shell"), Some(42));
        assert_eq!(maker_of("nc-shell-x-7", "nc-shell"), None);
        assert_eq!(maker_of("nc-shell-42", "nc-shell"), None);
        assert_eq!(maker_of("nc-other-42-7", "nc-shell"), None);
    }

    /// A folder left by a process that ended goes; the running program's stays (Linux only).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_dead_processs_folders_go_and_a_live_ones_stay() {
        let temp = tempfile::tempdir().unwrap();
        let mut ended = std::process::Command::new("true").spawn().unwrap();
        ended.wait().unwrap();
        let dead = temp.path().join(format!("nc-shell-{}-1", ended.id()));
        let live = temp
            .path()
            .join(format!("nc-shell-{}-2", std::process::id()));
        for folder in [&dead, &live] {
            std::fs::create_dir(folder).unwrap();
            std::fs::write(folder.join("script"), "").unwrap();
        }
        remove_dead_private_folders(temp.path(), "nc-shell");
        assert!(!dead.exists());
        assert!(live.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_or_a_folder_others_may_write_is_not_ones_own() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let shared = temp.path().join("shared");
        std::fs::create_dir(&shared).unwrap();
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(!is_own(&shared, 0o022));
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(is_own(&shared, 0o022));
        assert!(!is_own(&shared, 0o077), "others read it");
        let link = temp.path().join("link");
        std::os::unix::fs::symlink(&shared, &link).unwrap();
        assert!(!is_own(&link, 0o022), "a link");
    }
}
