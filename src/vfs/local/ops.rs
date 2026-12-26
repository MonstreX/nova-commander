//! File operations (critical area: data loss).
//!
//! Safety rules enforced here, not in the UI:
//! - an existing directory is never made again (`make_dir` fails with `AlreadyExists`);
//! - a drive root is never deleted or moved to the Recycle Bin;
//! - `remove` takes one object at a time: a folder only when it is empty (or is a link), so what is
//!   inside is always the caller's decision (`jobs::delete`, FAR's questions);
//! - a file is saved through a uniquely named temporary sibling put in place at once, so a failed save
//!   keeps the old content and never removes a file this operation did not create; an existing file is
//!   replaced keeping its ACL and owner, attributes, creation time and named streams (`ReplaceFileW`),
//!   and one with several names (hard links) is written in place so that every name has the new
//!   content (as FAR's editor writes).
//!
//! Links (symbolic links, junctions) are deleted without touching what they point to. Copy and move
//! are `jobs::transfer` (ADR-0009).

use crate::platform;
use crate::platform::files::AsText as _;
use crate::platform::files::paths;
use crate::vfs::Removal;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// How many temporary names `write_atomic` tries before giving up.
const TEMP_NAME_ATTEMPTS: u32 = 100;

/// Creates `parent/name` (nested names like `a\b` are allowed). Fails if it already exists. Spaces
/// around the name go (FAR's `with_trim`); a last dot stays: `d.` is not its sibling `d`.
pub fn make_dir(parent: &Path, name: &str) -> io::Result<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid_input("directory name is empty"));
    }
    let path = parent.join(name);
    let exact = platform::files::exact_path(&path);
    ensure_absent(&exact)?;
    fs::create_dir_all(&exact)?;
    Ok(path)
}

/// One file copied between disks, by the program and by the helper's `CopyFile` alike: decrypted
/// (FAR's `MCopyEncryptWarn` answered Decrypt) or as it is.
pub fn copy_file(
    from: &Path,
    to: &Path,
    decrypt: bool,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<()> {
    if decrypt {
        platform::files::copy_file_decrypting(from, to, progress)
    } else {
        platform::files::copy_file(from, to, progress)
    }
}

/// Removes one object for the provider's `remove`: a file or a link to a file, an empty folder or a link
/// to a folder (never followed), or a file or folder into the Recycle Bin. A read-only object loses
/// the attribute first, as FAR does after its question: Windows refuses to delete it otherwise.
pub fn remove(path: &Path, how: Removal) -> io::Result<()> {
    if paths::is_root(path) {
        return Err(invalid_input(
            crate::lang::msg!(OpsDriveRoot, "refusing to delete a drive root").text(),
        ));
    }
    // The name exactly: `a ` must never reach its sibling `a` (FAR's `nt_path`).
    let exact = platform::files::exact_path(path);
    match how {
        Removal::Trash if platform::files::TRASH_TRIMS_NAMES && ends_in_space_or_dot(path) => {
            Err(io::Error::new(
                io::ErrorKind::InvalidFilename,
                crate::lang::msg!(
                    OpsBinNameEnd,
                    "the Recycle Bin cannot take a name that ends with a space or a dot"
                )
                .text(),
            ))
        }
        Removal::Trash => platform::files::move_to_trash(path),
        Removal::File => {
            clear_read_only(&exact)?;
            platform::files::remove_file(&exact)
        }
        Removal::EmptyDir => {
            clear_read_only(&exact)?;
            platform::files::remove_empty_dir(&exact)
        }
    }
}

/// A name anywhere in the path that the shell might take for another one (Win32 drops such ends of
/// the last name; whether the shell keeps them inside the path is not worth finding out on a user's
/// files).
fn ends_in_space_or_dot(path: &Path) -> bool {
    path.components().any(|component| match component {
        std::path::Component::Normal(name) => {
            let name = name.text();
            name.ends_with(' ') || name.ends_with('.')
        }
        _ => false,
    })
}

/// Windows' read-only attribute keeps a file from being deleted; Unix asks the folder only, so a mode
/// is left as it is (another user's file could not take a change anyway).
fn clear_read_only(path: &Path) -> io::Result<()> {
    if !platform::files::READ_ONLY_BLOCKS_DELETE {
        return Ok(());
    }
    if fs::symlink_metadata(path)?.permissions().readonly() {
        platform::files::set_read_only(path, false)?;
    }
    Ok(())
}

/// Replaces the content of `path`: write a temporary sibling, flush it to disk, put it in place (keeping the
/// old file's metadata); a file with several names is written in place. Refuses to replace a symbolic
/// link (the rename would turn the link into a plain file).
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    save_streamed(path, &mut |out| out.write_all(contents), &mut || {})
}

/// The viewer's bytes typed (ADR-0027) written into `path` in place (R7 review E6: in `vfs`, a critical
/// area): each run of them where it is; refused when the file is
/// no longer as long as it was read (`read`): another file, or cut (R7 review C9: the bytes went into
/// whatever was there, past a shorter one's end with zeros before them).
pub fn write_bytes_in_place(
    path: &Path,
    changed: &std::collections::BTreeMap<u64, u8>,
    read: Option<u64>,
) -> io::Result<()> {
    use std::io::{Seek, SeekFrom};
    // The name exactly: `a ` never reaches its sibling `a` (R7 review C4).
    let exact = platform::files::exact_path(path);
    // As root never through another user's link (review R1v C7).
    let mut file = platform::files::open_to_write(&exact)?;
    let now = file.metadata()?.len();
    if read.is_some_and(|read| read != now)
        || changed.keys().next_back().is_some_and(|&at| at >= now)
    {
        return Err(io::Error::other(
            crate::lang::msg!(
                OpsFileChanged,
                "The file changed since it was read: the bytes are not written"
            )
            .text(),
        ));
    }
    let mut runs: Vec<(u64, Vec<u8>)> = Vec::new();
    for (&at, &byte) in changed {
        match runs.last_mut() {
            Some((start, bytes)) if *start + bytes.len() as u64 == at => bytes.push(byte),
            _ => runs.push((at, vec![byte])),
        }
    }
    for (at, bytes) in runs {
        file.seek(SeekFrom::Start(at))?;
        file.write_all(&bytes)?;
    }
    file.sync_all()
}

/// [`write_atomic`] for content too big to hold: `write` streams it into the temporary sibling (an
/// error, a stop too, removes it and leaves the file as it was); `written` runs once it is on the
/// disk, before it takes the file's place (the editor reads the old file then: its undo's bytes).
/// A file with several names, and on Unix every file (far2l's save: its ACL, extended attributes and
/// owner stay), gets the content copied over it from the temporary file, which goes.
pub fn save_streamed(
    path: &Path,
    write: &mut dyn FnMut(&mut dyn Write) -> io::Result<()>,
    written: &mut dyn FnMut(),
) -> io::Result<()> {
    // The name exactly: saving `a ` must never reach its sibling `a`.
    let exact = platform::files::exact_path(path);
    if fs::symlink_metadata(&exact).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            crate::lang::msg!(
                OpsSaveThroughLink,
                "{0} is a link; saving through links is not supported"
            )
            .fill(&[&path.display()]),
        ));
    }
    let existing = fs::symlink_metadata(&exact).is_ok_and(|metadata| metadata.is_file());
    let names = existing
        && (platform::files::SAVES_IN_PLACE
            || platform::files::name_count(&exact).is_ok_and(|names| names > 1));
    let (temp_path, file) = match create_temp_sibling(&exact) {
        Ok(made) => made,
        // A folder the user may not write, with a file they may: the file written over (far2l's save)
        // from a whole copy made in the user's own temporary folder.
        Err(error) if existing && error.kind() == io::ErrorKind::PermissionDenied => {
            return save_from_elsewhere(&exact, write, written);
        }
        Err(error) => return Err(error),
    };
    // From here on the temporary file is ours, so removing it on failure is safe.
    let mut out = io::BufWriter::new(file);
    let done = write(&mut out)
        .and_then(|()| out.into_inner().map_err(io::IntoInnerError::into_error))
        .and_then(|file| file.sync_all());
    if let Err(error) = done {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }
    written();
    if names {
        return in_place_end(write_in_place(&exact, &temp_path), &temp_path);
    }
    let result = put_in_place(&temp_path, &exact, existing);
    let Err(error) = result else {
        return Ok(());
    };
    // The old file gone and the new one not in its place: the temporary file holds the only copy, kept
    // and named in the error.
    if existing && fs::symlink_metadata(&exact).is_err() {
        return Err(kept_in(error, &temp_path));
    }
    // Best effort cleanup of our own temporary file; the original error is what the caller needs.
    let _ = fs::remove_file(&temp_path);
    Err(error)
}

/// No temporary file can be made beside `path` (its folder is not the user's to write): the content
/// streamed whole into a private folder of the user's temporary folder first, then written over the file
/// itself, as far2l saves (review R1v C1: the file was cut before the content was written, and the
/// editor's unchanged bytes are read from that very file - it was saved empty). `written` runs between,
/// as for a sibling; a write over the file that breaks off keeps the copy and names it.
fn save_from_elsewhere(
    path: &Path,
    write: &mut dyn FnMut(&mut dyn Write) -> io::Result<()>,
    written: &mut dyn FnMut(),
) -> io::Result<()> {
    let folder = platform::files::new_private_folder(&std::env::temp_dir(), "nc-save")?;
    let temp_path = folder.join(path.file_name().unwrap_or_else(|| "saved".as_ref()));
    let done = platform::files::create_new_private(&temp_path).and_then(|file| {
        let mut out = io::BufWriter::new(file);
        write(&mut out)?;
        out.into_inner()
            .map_err(io::IntoInnerError::into_error)?
            .sync_all()
    });
    if let Err(error) = done {
        let _ = fs::remove_file(&temp_path);
        let _ = fs::remove_dir(&folder);
        return Err(error);
    }
    written();
    let result = in_place_end(write_in_place(path, &temp_path), &temp_path);
    // Empty unless the copy was kept, named in the error.
    let _ = fs::remove_dir(&folder);
    result
}

/// The saved temporary file in place of `path`: replacing an existing file keeps its metadata; where the
/// system cannot replace (another OS, a file system without it), a rename as before.
fn put_in_place(temp_path: &Path, path: &Path, existing: bool) -> io::Result<()> {
    if !existing {
        // A new file: the mode new files get, not the temporary file's private one.
        platform::files::end_private(temp_path)?;
        return fs::rename(temp_path, path);
    }
    match platform::files::replace_file(path, temp_path) {
        Ok(()) => Ok(()),
        // The old file went and the new one did not take its name: it is put there now.
        Err(platform::files::Replaced::Moved) => fs::rename(temp_path, path),
        // Nothing replaced (no such call here, a file system without it): a rename, as before.
        Err(platform::files::Replaced::Untouched) => fs::rename(temp_path, path),
    }
}

/// `error` with the place of the temporary file that holds the saved content.
fn kept_in(error: io::Error, temp_path: &Path) -> io::Error {
    io::Error::new(
        error.kind(),
        crate::lang::msg!(OpsSavedContentIn, "{0}; the saved content is in {1}")
            .fill(&[&error, &temp_path.display()]),
    )
}

/// How writing over a file failed.
enum InPlace {
    /// Before anything was written over it.
    Untouched(io::Error),
    /// Once it was cut.
    Cut(io::Error),
}

/// The temporary file after it was copied over the file: gone, unless the file was cut and written in
/// part (a full disk, the network) - then it holds the only whole copy, kept and named (R7 review C3:
/// it was removed, both versions lost).
fn in_place_end(copied: Result<(), InPlace>, temp_path: &Path) -> io::Result<()> {
    match copied {
        Ok(()) => {
            let _ = fs::remove_file(temp_path);
            Ok(())
        }
        // Nothing written over the file yet: it is as it was.
        Err(InPlace::Untouched(error)) => {
            let _ = fs::remove_file(temp_path);
            Err(error)
        }
        Err(InPlace::Cut(error)) => Err(kept_in(error, temp_path)),
    }
}

/// The complete copy `saved` written over the file `path` itself, so each of its names (hard links)
/// sees it (FAR's and far2l's overwrite of the file). On failure `saved` stays where it is; the error
/// names it and is `true` when `path` was cut already (`saved` is then the only whole copy).
pub fn write_over(path: &Path, saved: &Path) -> Result<(), (io::Error, bool)> {
    match write_in_place(path, saved) {
        Ok(()) => Ok(()),
        Err(InPlace::Untouched(error)) => Err((error, false)),
        Err(InPlace::Cut(error)) => Err((kept_in(error, saved), true)),
    }
}

/// The saved temporary file copied over the file itself (every name of it sees it; not atomic).
fn write_in_place(path: &Path, saved: &Path) -> Result<(), InPlace> {
    let mut source = fs::File::open(saved).map_err(InPlace::Untouched)?;
    let mut file = crate::platform::files::open_to_overwrite(path).map_err(InPlace::Untouched)?;
    io::copy(&mut source, &mut file).map_err(InPlace::Cut)?;
    file.sync_all().map_err(InPlace::Cut)
}

/// Name of the n-th temporary file candidate for saving `path`.
fn temp_candidate(path: &Path, attempt: u32) -> io::Result<PathBuf> {
    let file_name = path
        .file_name()
        .ok_or_else(|| invalid_input("path has no file name"))?;
    let suffix = format!(".nc-save-{}-{attempt}.tmp", std::process::id());
    // A name the suffix would take past a name's 255 characters goes without it (R7 review C10: such a
    // file could not be saved).
    let long = file_name.text().encode_utf16().count() + suffix.len() > 255;
    let mut temp_name = match long {
        true => std::ffi::OsString::new(),
        false => file_name.to_os_string(),
    };
    temp_name.push(suffix);
    Ok(path.with_file_name(temp_name))
}

/// Creates a temporary file next to `path` under a free name; never opens an existing file. A name
/// refused (Windows: an earlier one still to be deleted answers "access denied") gives way to the next
/// (review R1v C1); a fourth refusal in a row (a folder nobody may write) is the answer.
fn create_temp_sibling(path: &Path) -> io::Result<(PathBuf, fs::File)> {
    for attempt in 0..TEMP_NAME_ATTEMPTS {
        let candidate = temp_candidate(path, attempt)?;
        // Only the owner may read it until it takes the original's mode (`~/.netrc` stays private).
        let opened = crate::platform::files::create_new_private(&candidate);
        match opened {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied && attempt < 3 => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary file name next to the file",
    ))
}

fn ensure_absent(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            crate::lang::msg!(OpsAlreadyExists, "{0} already exists").fill(&[&path.display()]),
        ));
    }
    Ok(())
}

fn invalid_input(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

#[cfg(test)]
#[path = "ops_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "ops_save_tests.rs"]
mod save_tests;
