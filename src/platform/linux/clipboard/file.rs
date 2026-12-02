//! far2l's own clipboard: a file in the user's cache, in a folder of the user's own, written whole
//! before it takes the old text's place.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// `nova-commander/clipboard` in `$XDG_CACHE_HOME`, else in `~/.cache` (far2l's `InMyCache`); with no
/// home `nova-commander-<uid>/clipboard` in the temporary folder.
pub(super) fn cache_file(var: &dyn Fn(&str) -> Option<OsString>) -> PathBuf {
    let cache = (var("XDG_CACHE_HOME").map(PathBuf::from))
        .filter(|folder| folder.is_absolute())
        .or_else(|| {
            (var("HOME").filter(|home| !home.is_empty()))
                .map(|home| Path::new(&home).join(".cache"))
        });
    match cache {
        Some(cache) => cache.join("nova-commander").join("clipboard"),
        None => {
            let uid = rustix::process::geteuid().as_raw();
            (std::env::temp_dir().join(format!("nova-commander-{uid}"))).join("clipboard")
        }
    }
}

/// `file`'s folder when it is the user's own, that no one else may write (review of the Linux
/// implementation A6: one another user made first in `/tmp` would get the text, or swap it).
pub(super) fn own_folder(file: &Path) -> io::Result<&Path> {
    let folder = file.parent().unwrap_or(Path::new("/"));
    if crate::platform::files::is_own(folder, 0o022) {
        return Ok(folder);
    }
    let error = format!(
        "The clipboard's folder {} is not the user's own",
        folder.display()
    );
    Err(io::Error::new(io::ErrorKind::PermissionDenied, error))
}

/// `bytes` in `file`, only the user reading it, in a folder of the user's own; the old text stays until
/// the new one is whole.
pub(super) fn write_file(file: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if let Some(folder) = file.parent() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true).mode(0o700).create(folder)?;
    }
    let folder = own_folder(file)?;
    let temporary = folder.join(format!(".clipboard-{}", std::process::id()));
    // One a run with this process number left behind; the folder is the user's alone.
    let _ = std::fs::remove_file(&temporary);
    let mut out = crate::platform::files::create_new_private(&temporary)?;
    let written = out.write_all(bytes).and_then(|()| out.sync_all());
    drop(out);
    let moved = written.and_then(|()| std::fs::rename(&temporary, file));
    if moved.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    moved
}
