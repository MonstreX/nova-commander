//! Files marked read-only removed and replaced on every Windows alike: `std` gets past the mark by calls
//! Windows has since 10 1607, and is refused before it (U19). Elsewhere the folder alone is asked, so these
//! are `std`'s own.

use std::io;
use std::path::Path;

/// `path`, a file or a link, removed, marked read-only or not.
pub fn remove_file(path: &Path) -> io::Result<()> {
    unmarked(path, || std::fs::remove_file(path))
}

/// `folder` removed with all in it, what is marked read-only too; a link in it goes, never what it leads
/// to.
pub fn remove_folder(folder: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if is_refused(&error) => {
            unmark_all(folder);
            std::fs::remove_dir_all(folder)
        }
        done => done,
    }
}

/// `from` put in `to`'s place, a file there marked read-only or not.
pub fn rename_over(from: &Path, to: &Path) -> io::Result<()> {
    unmarked(to, || std::fs::rename(from, to))
}

fn is_refused(error: &io::Error) -> bool {
    cfg!(windows) && error.kind() == io::ErrorKind::PermissionDenied
}

/// `action`, once more without `path`'s mark when it is refused; the mark is put back when that is no
/// help.
fn unmarked(path: &Path, mut action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let refused = match action() {
        Err(error) if is_refused(&error) => error,
        done => return done,
    };
    let Some(marked) = unmark(path) else {
        return Err(refused);
    };
    action().inspect_err(|_| {
        #[cfg(windows)]
        let _ = super::files::set_own_attributes(path, marked);
        #[cfg(not(windows))]
        let _ = marked;
    })
}

/// The read-only mark taken off `path` itself: the attributes it had, none when it was not marked or
/// keeps the mark.
#[cfg(windows)]
fn unmark(path: &Path) -> Option<u32> {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;
    let marked = std::fs::symlink_metadata(path).ok()?.file_attributes();
    if marked & FILE_ATTRIBUTE_READONLY == 0 {
        return None;
    }
    super::files::set_own_attributes(path, marked & !FILE_ATTRIBUTE_READONLY).ok()?;
    Some(marked)
}

/// No mark keeps a file from being removed here.
#[cfg(not(windows))]
fn unmark(_path: &Path) -> Option<u32> {
    None
}

/// The marks taken off `folder` and all in it; what cannot be is left for the removal to tell of.
fn unmark_all(folder: &Path) {
    let _ = unmark(folder);
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        // A link is no folder here: nothing behind it is touched.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            unmark_all(&entry.path());
        } else {
            let _ = unmark(&entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_only(path: &Path) {
        std::fs::write(path, "old").unwrap();
        let mut marked = std::fs::metadata(path).unwrap().permissions();
        marked.set_readonly(true);
        std::fs::set_permissions(path, marked).unwrap();
    }

    #[cfg(windows)]
    fn is_marked(path: &Path) -> bool {
        std::fs::metadata(path).unwrap().permissions().readonly()
    }

    #[test]
    fn files_marked_read_only_are_removed_and_replaced() {
        let temp = tempfile::tempdir().unwrap();
        let (file, new) = (temp.path().join("file"), temp.path().join("new"));
        read_only(&file);
        remove_file(&file).unwrap();
        assert!(!file.exists());
        read_only(&file);
        std::fs::write(&new, "new").unwrap();
        rename_over(&new, &file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        let folder = temp.path().join("folder");
        std::fs::create_dir_all(folder.join("inner")).unwrap();
        read_only(&folder.join("one"));
        read_only(&folder.join("inner").join("two"));
        remove_folder(&folder).unwrap();
        assert!(!folder.exists());
    }

    /// A link into a folder outside: the link goes, what it leads to keeps its mark.
    #[cfg(windows)]
    #[test]
    fn what_a_link_leads_to_keeps_its_mark() {
        let temp = tempfile::tempdir().unwrap();
        let outside = temp.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        let file = outside.join("file");
        read_only(&file);
        let folder = temp.path().join("folder");
        std::fs::create_dir(&folder).unwrap();
        let link = folder.join("link");
        crate::system::junction(&outside, &link).unwrap();
        unmark_all(&folder);
        assert!(is_marked(&file));
        remove_folder(&folder).unwrap();
        assert!(!folder.exists() && is_marked(&file));
    }

    /// As before Windows 10 1607: refused while the mark is there.
    #[cfg(windows)]
    #[test]
    fn a_refused_action_is_done_without_the_mark_and_a_failed_one_leaves_it() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("file");
        read_only(&file);
        let refused = || Err(io::Error::from(io::ErrorKind::PermissionDenied));
        assert!(unmarked(&file, refused).is_err());
        assert!(is_marked(&file), "the mark is back");
        unmarked(&file, || match is_marked(&file) {
            true => refused(),
            false => std::fs::remove_file(&file),
        })
        .unwrap();
        assert!(!file.exists());
        let folder = temp.path().join("folder");
        std::fs::create_dir_all(folder.join("inner")).unwrap();
        let inner = folder.join("inner").join("two");
        read_only(&inner);
        unmark_all(&folder);
        assert!(!is_marked(&inner));
    }
}
