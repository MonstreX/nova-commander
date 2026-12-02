//! far2l's `IntChDir` on Unix: an absolute path typed on a provider's panel that is a local folder is
//! the disk's (review R1v E12). Whether it is a folder is asked off the screen's thread; a disk that
//! does not answer in time is taken for no folder (review R1v.7, ADR-0019).

use std::sync::mpsc;
use std::time::Duration;

use crate::vfs::VfsPath;

/// How long the screen's thread waits for the folder's answer.
const WAIT: Duration = Duration::from_millis(250);

/// `input` (a name freed of quotes) typed on `base`: the local folder it names when it is one, else
/// `base`'s own resolve.
pub(super) fn resolve_typed(base: &VfsPath, input: &str) -> VfsPath {
    local_folder(base, input).unwrap_or_else(|| base.resolve_exact(input))
}

fn local_folder(base: &VfsPath, input: &str) -> Option<VfsPath> {
    let candidate = base.local_candidate(input)?;
    let path = candidate.as_local()?.to_path_buf();
    let (sender, answer) = mpsc::channel();
    std::thread::Builder::new()
        .name("typed folder".to_string())
        .spawn(move || {
            let _ = sender.send(path.is_dir());
        })
        .ok()?;
    answer
        .recv_timeout(WAIT)
        .unwrap_or(false)
        .then_some(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_local_folder_leaves_the_provider_where_paths_may_be_local() {
        let home = VfsPath::parse("sftp://user@host/home/user");
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().display().to_string();
        // Unix's `/tmp/...` by far2l's rule, Windows' `C:\...` by its drive.
        assert_eq!(resolve_typed(&home, &folder), temp.path());
        let missing = resolve_typed(&home, "/no-such-folder-of-the-tests");
        assert_eq!(
            missing.to_string(),
            "sftp://user@host/no-such-folder-of-the-tests"
        );
        assert_eq!(
            resolve_typed(&home, "a").to_string(),
            "sftp://user@host/home/user/a"
        );
    }
}
