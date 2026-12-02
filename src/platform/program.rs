//! The program's own executable (ADR-0036): the one it starts again (the command line's runner, the
//! elevated helper). An update renames it `<name>.nc-old` and puts the new one in its place; this
//! instance goes on starting its own version from the renamed file, never the new one beside it.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// The executable after an update renamed it; none: the system's answer.
static RENAMED: RwLock<Option<PathBuf>> = RwLock::new(None);

/// The running program's executable, wherever an update has put it.
pub fn own_exe() -> io::Result<PathBuf> {
    let renamed = RENAMED.read().ok().and_then(|renamed| renamed.clone());
    match renamed {
        Some(path) => Ok(path),
        None => std::env::current_exe(),
    }
}

/// The running program's executable is now `path` (an update renamed it).
pub fn set_own_exe(path: PathBuf) {
    if let Ok(mut renamed) = RENAMED.write() {
        *renamed = Some(path);
    }
}

/// Whether a running process was started from `path`: Linux lets a running program's file be removed,
/// so an old instance's renamed executable is kept while it runs. Windows refuses to remove it itself.
#[cfg(target_os = "linux")]
pub fn runs_a_process(path: &Path) -> bool {
    let Ok(path) = std::fs::canonicalize(path) else {
        return false;
    };
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    entries
        .flatten()
        .filter(|entry| {
            (entry.file_name().to_string_lossy())
                .bytes()
                .all(|byte| byte.is_ascii_digit())
        })
        .any(|entry| std::fs::read_link(entry.path().join("exe")).is_ok_and(|exe| exe == path))
}

/// Whether a running process was started from `path`: Windows refuses to remove such a file itself.
#[cfg(not(target_os = "linux"))]
pub fn runs_a_process(_path: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_running_program_is_found_by_its_file() {
        let exe = std::env::current_exe().unwrap();
        assert_eq!(runs_a_process(&exe), cfg!(target_os = "linux"));
        let temp = tempfile::tempdir().unwrap();
        let other = temp.path().join("not-running");
        std::fs::write(&other, "x").unwrap();
        assert!(!runs_a_process(&other));
    }
}
