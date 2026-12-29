//! The program's own copies of the user's files (a file viewed out of an archive, a plugin's library)
//! removed: a copy keeps the read-only mark, and before Windows 10 1607 `std` is refused by it (U19).

use std::io;
use std::path::Path;

/// `folder`, one the program made, removed with all in it.
pub fn remove_own_folder(folder: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if is_refused(&error) => {
            unmark_all(folder);
            std::fs::remove_dir_all(folder)
        }
        done => done,
    }
}

/// `file`, one the program made, removed.
pub fn remove_own_file(file: &Path) -> io::Result<()> {
    match std::fs::remove_file(file) {
        Err(error) if is_refused(&error) => {
            super::set_read_only(file, false)?;
            std::fs::remove_file(file)
        }
        done => done,
    }
}

fn is_refused(error: &io::Error) -> bool {
    super::READ_ONLY_BLOCKS_DELETE && error.kind() == io::ErrorKind::PermissionDenied
}

/// The marks taken off all in `folder`; what cannot be is left for the removal to tell of.
fn unmark_all(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        // A link is no folder here: nothing behind it is touched.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            unmark_all(&entry.path());
        }
        let _ = super::set_read_only(&entry.path(), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_marked_read_only_are_removed() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("copy");
        std::fs::create_dir_all(folder.join("inner")).unwrap();
        let marked = [folder.join("one"), folder.join("inner").join("two")];
        for file in &marked {
            std::fs::write(file, "text").unwrap();
            super::super::set_read_only(file, true).unwrap();
        }
        let one = temp.path().join("one");
        std::fs::copy(&marked[0], &one).unwrap();
        if super::super::READ_ONLY_BLOCKS_DELETE {
            unmark_all(&folder);
            let is_marked = |file: &std::path::PathBuf| {
                std::fs::metadata(file).unwrap().permissions().readonly()
            };
            assert!(!marked.iter().any(is_marked));
        }
        remove_own_folder(&folder).unwrap();
        remove_own_file(&one).unwrap();
        assert!(!folder.exists() && !one.exists());
    }
}
