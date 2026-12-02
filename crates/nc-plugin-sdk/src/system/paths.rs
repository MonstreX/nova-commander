//! A path made whole as FAR's `ConvertNameToFull` makes it: from the process' folder when relative,
//! `.` left out and `..` taking the name before it (`GetFullPathName` on Windows; Unix's own
//! `std::path::absolute` keeps them, far2l folds them by the names).

use std::path::{Component, Path, PathBuf};

/// `path` whole, its `.` and `..` folded (the root's stays: `/..` is `/`).
pub fn whole_path(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                let last = out.components().next_back();
                if !matches!(last, Some(Component::RootDir | Component::Prefix(_)) | None) {
                    out.pop();
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_are_folded_by_the_names() {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        let base = Path::new(root).join("a").join("b");
        assert_eq!(
            whole_path(&base.join("..").join(".").join("c")),
            Path::new(root).join("a").join("c")
        );
        assert_eq!(
            whole_path(&Path::new(root).join("..").join("x")),
            Path::new(root).join("x"),
            "nothing above the root"
        );
    }
}
