//! Copying, moving and replacing files on Linux (ADR-0009 §4-§6, S7.4). A copy is the file system's
//! clone where it shares blocks (`FICLONE`: Btrfs, XFS, bcachefs), else the kernel's copy in chunks
//! (`copy_file_range`, server-side on NFS 4.2 and SMB), else reads and writes; it takes the source's
//! mode and last write time, as Windows' `CopyFileEx` takes its attributes and time, and is never made
//! over an existing file. A cancelled or failed copy leaves nothing behind.

use std::fs::{File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use rustix::fs::{Advice, AtFlags, Mode, OFlags, RenameFlags};
use rustix::io::Errno;

/// The bytes each step of a copy moves between two reports.
const CHUNK: usize = 1 << 20;

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "copy cancelled")
}

/// Windows' EFS only: nothing on Linux is encrypted by the file system so that a copy could lose it.
pub fn loses_encryption(_source: &Path, _destination: &Path) -> bool {
    false
}

/// Copies `source` to the new file `destination` (one that exists is an error), with its mode and
/// last write time; `report(done, total)` after each chunk, its `false` cancels. A FIFO or a device is
/// made again as a node, never read (far2l's `ShellCopyFile`: `mkfifo` / `mknod`); a socket cannot be.
pub fn copy_file(
    source: &Path,
    destination: &Path,
    report: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<()> {
    // What the source leads to and the copy's folder as root goes along their paths (review C3).
    let object = File::from(super::pinned::object(source)?);
    let kind = object.metadata()?;
    let at = super::pinned::pin(destination)?;
    if !kind.is_file() {
        return make_node(&kind, &at);
    }
    // Not blocking, not taking a terminal: what is opened is told again by its own `fstat`, so a FIFO
    // put in the file's place meanwhile is not waited on.
    let input = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(super::pinned::through(&object, source))?;
    let metadata = input.metadata()?;
    if !metadata.is_file() {
        return make_node(&metadata, &at);
    }
    // Only its owner may read it until it is whole and has its own mode; never over what is there.
    let output = File::from(rustix::fs::openat(
        &at.dir,
        &at.name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o600),
    )?);
    let result = copy_open(&input, &output, &metadata, report);
    if result.is_err() {
        drop(output);
        let _ = rustix::fs::unlinkat(&at.dir, &at.name, AtFlags::empty());
    }
    result
}

/// A FIFO or a device node like `source` at `destination` (its kind, permissions and device number).
fn make_node(source: &std::fs::Metadata, destination: &super::pinned::Pinned) -> io::Result<()> {
    use rustix::fs::FileType;
    use std::os::unix::fs::FileTypeExt;
    let kind = source.file_type();
    let node = if kind.is_fifo() {
        FileType::Fifo
    } else if kind.is_char_device() {
        FileType::CharacterDevice
    } else if kind.is_block_device() {
        FileType::BlockDevice
    } else {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "a socket cannot be copied",
        ));
    };
    let mode = rustix::fs::Mode::from_raw_mode(source.mode() & 0o7777);
    rustix::fs::mknodat(
        &destination.dir,
        &destination.name,
        node,
        mode,
        source.rdev(),
    )?;
    Ok(())
}

fn copy_open(
    input: &File,
    output: &File,
    metadata: &std::fs::Metadata,
    report: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<()> {
    let size = metadata.len();
    if !report(0, size) {
        return Err(cancelled());
    }
    copy_contents(input, output, size, report)?;
    // The source's mode as far2l's "Copy files access mode", but set-user-ID and set-group-ID: the copy
    // is the copier's, so they would run another's program as the copier (as root through the helper).
    // "Copy" rights give them back once the owner and group are the source's.
    output.set_permissions(Permissions::from_mode(metadata.mode() & 0o1777))?;
    output.set_modified(metadata.modified()?)?;
    Ok(())
}

/// The contents: a clone when the file system can, else the kernel's copy, else reads and writes.
fn copy_contents(
    input: &File,
    output: &File,
    size: u64,
    report: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<()> {
    if size > 0 && rustix::fs::ioctl_ficlone(output, input).is_ok() {
        return if report(size, size) {
            Ok(())
        } else {
            Err(cancelled())
        };
    }
    if is_sparse(input, size) && copy_sparse(input, output, size, report)? {
        return Ok(());
    }
    let mut done = 0_u64;
    let mut kernel = true;
    let mut buffer = Vec::new();
    loop {
        let moved = if kernel {
            match rustix::fs::copy_file_range(input, None, output, None, CHUNK) {
                Ok(moved) => moved,
                Err(Errno::INTR) => continue,
                // Another file system, an old kernel, a file system without it: reads and writes.
                Err(Errno::XDEV | Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) if done == 0 => {
                    kernel = false;
                    continue;
                }
                Err(error) => return Err(error.into()),
            }
        } else {
            buffer.resize(CHUNK, 0);
            let read = (&*input).read(&mut buffer)?;
            (&*output).write_all(&buffer[..read])?;
            read
        };
        // The kernel's first 0 may be a file system that copies nothing of a file whose size it does not
        // know (procfs, sysfs, some FUSE ones): reads and writes then go on to the end.
        if moved == 0 && kernel && done == 0 {
            kernel = false;
            continue;
        }
        if moved == 0 {
            return Ok(());
        }
        done += u64::try_from(moved).unwrap_or(u64::MAX);
        if !report(done, size.max(done)) {
            return Err(cancelled());
        }
    }
}

/// Whether the file holds fewer blocks than its size: it has holes (`st_blocks` counts 512-byte units).
fn is_sparse(input: &File, size: u64) -> bool {
    input
        .metadata()
        .is_ok_and(|metadata| metadata.blocks().saturating_mul(512) < size)
}

/// A sparse file copied as far2l's "Produce sparse files": only its data, found by `SEEK_DATA` /
/// `SEEK_HOLE`, written at its places; the holes stay holes and the size is set at the end. False when
/// the file system cannot tell its holes (nothing written then).
fn copy_sparse(
    input: &File,
    output: &File,
    size: u64,
    report: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<bool> {
    use rustix::fs::SeekFrom;
    use std::os::unix::fs::FileExt;
    let mut buffer = vec![0; CHUNK];
    let mut at = 0_u64;
    while at < size {
        let start = match rustix::fs::seek(input, SeekFrom::Data(at)) {
            Ok(start) => start,
            // No data past `at`: the rest is a hole.
            Err(Errno::NXIO) => break,
            Err(Errno::INVAL | Errno::OPNOTSUPP) if at == 0 => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        let end = rustix::fs::seek(input, SeekFrom::Hole(start))?.min(size);
        let mut from = start;
        while from < end {
            let want = usize::try_from((end - from).min(CHUNK as u64)).unwrap_or(CHUNK);
            let read = input.read_at(&mut buffer[..want], from)?;
            if read == 0 {
                break;
            }
            output.write_all_at(&buffer[..read], from)?;
            from += read as u64;
            if !report(from, size) {
                return Err(cancelled());
            }
        }
        at = end.max(from);
    }
    output.set_len(size)?;
    if !report(size, size) {
        return Err(cancelled());
    }
    Ok(true)
}

/// Opens a file to read what the disk holds, not the cache: what is written of it goes to the disk
/// first, then its pages leave the cache (the verify of a copy).
pub fn open_past_cache(path: &Path) -> io::Result<File> {
    let file = File::open(path)?;
    rustix::fs::fdatasync(&file)?;
    rustix::fs::fadvise(&file, 0, None, Advice::DontNeed)?;
    Ok(file)
}

/// A rename; without `replace` an existing `target` is never touched (`RENAME_NOREPLACE`; looked at
/// first where the file system lacks it). Across file systems it is `CrossesDevices`.
pub fn move_file(source: &Path, target: &Path, replace: bool) -> io::Result<()> {
    // Both folders as root goes along their paths (review C3).
    let (from, to) = (super::pinned::pin(source)?, super::pinned::pin(target)?);
    let rename = || rustix::fs::renameat(&from.dir, &from.name, &to.dir, &to.name);
    if replace {
        return Ok(rename()?);
    }
    match rustix::fs::renameat_with(
        &from.dir,
        &from.name,
        &to.dir,
        &to.name,
        RenameFlags::NOREPLACE,
    ) {
        Ok(()) => Ok(()),
        Err(Errno::INVAL | Errno::NOSYS) => {
            if rustix::fs::statat(&to.dir, &to.name, AtFlags::SYMLINK_NOFOLLOW).is_ok() {
                return Err(io::Error::from(io::ErrorKind::AlreadyExists));
            }
            Ok(rename()?)
        }
        Err(error) => Err(error.into()),
    }
}

/// `replacement` in the place of `original` in one step, with the original's mode (and its owner and
/// group where allowed), as Windows' `ReplaceFile` keeps them.
pub fn replace_file(
    original: &Path,
    replacement: &Path,
) -> Result<(), crate::platform::files::Replaced> {
    let untouched = |_| crate::platform::files::Replaced::Untouched;
    let metadata = std::fs::metadata(original).map_err(untouched)?;
    let mode = Permissions::from_mode(metadata.mode() & 0o7777);
    // As root never through a link put in the replacement's place (stage review R7L.14, finding 2).
    let held = super::pinned::held(replacement).map_err(untouched)?;
    std::fs::set_permissions(&held.path, mode).map_err(untouched)?;
    // Another owner is the administrator's to give: the replacement stays the user's.
    let _ = rustix::fs::chown(
        &held.path,
        Some(rustix::fs::Uid::from_raw(metadata.uid())),
        Some(rustix::fs::Gid::from_raw(metadata.gid())),
    );
    std::fs::rename(replacement, original).map_err(untouched)
}

/// Read-only as Unix has it: no one may write (`a-w`); writable again for its owner (`u+w`).
pub fn set_read_only(path: &Path, read_only: bool) -> io::Result<()> {
    let object = super::pinned::object(path)?;
    let at = super::pinned::through(&object, path);
    let mode = std::fs::metadata(&at)?.mode() & 0o7777;
    let mode = if read_only {
        mode & !0o222
    } else {
        mode | 0o200
    };
    std::fs::set_permissions(&at, Permissions::from_mode(mode))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().mode() & 0o7777
    }

    #[test]
    fn a_copy_has_the_contents_mode_and_time_and_never_goes_over_a_file() {
        let temp = tempfile::tempdir().unwrap();
        let (source, copy) = (temp.path().join("a"), temp.path().join("b"));
        let contents: Vec<u8> = (0..3 * CHUNK + 17).map(|at| (at % 251) as u8).collect();
        std::fs::write(&source, &contents).unwrap();
        std::fs::set_permissions(&source, Permissions::from_mode(0o751)).unwrap();
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        File::options()
            .write(true)
            .open(&source)
            .unwrap()
            .set_modified(time)
            .unwrap();
        let mut reports = Vec::new();
        copy_file(&source, &copy, &mut |done, total| {
            reports.push((done, total));
            true
        })
        .unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), contents);
        assert_eq!(mode(&copy), 0o751);
        assert_eq!(std::fs::metadata(&copy).unwrap().modified().unwrap(), time);
        assert_eq!(reports.first(), Some(&(0, contents.len() as u64)));
        assert_eq!(
            reports.last().map(|report| report.0),
            Some(contents.len() as u64)
        );
        let again = copy_file(&source, &copy, &mut |_, _| true).unwrap_err();
        assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(
            std::fs::read(&copy).unwrap(),
            contents,
            "the file there stays"
        );
    }

    /// Review of the Linux implementation C2: a FIFO with no writer is made again as a FIFO, never
    /// opened (that would wait for ever); a socket is refused; a procfs file, whose size is 0, is
    /// copied whole (C12).
    #[test]
    fn a_fifo_is_made_again_a_socket_refused_and_a_procfs_file_copied_whole() {
        use std::os::unix::fs::FileTypeExt;
        let temp = tempfile::tempdir().unwrap();
        let (fifo, copy) = (temp.path().join("fifo"), temp.path().join("copy"));
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &fifo,
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::from_raw_mode(0o640),
            0,
        )
        .unwrap();
        copy_file(&fifo, &copy, &mut |_, _| true).unwrap();
        let made = std::fs::symlink_metadata(&copy).unwrap();
        assert!(made.file_type().is_fifo());
        assert_eq!(made.mode() & 0o777, 0o640 & !umask());

        let socket = temp.path().join("socket");
        let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let error = copy_file(&socket, &temp.path().join("s2"), &mut |_, _| true).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Unsupported);

        let status = temp.path().join("status");
        copy_file(Path::new("/proc/self/status"), &status, &mut |_, _| true).unwrap();
        assert!(std::fs::read_to_string(&status).unwrap().contains("Name:"));
    }

    /// Review of the Linux implementation A2: a set-user-ID program copied is the copier's, without the
    /// bit (the sticky bit and the rest kept); C11: a sparse file's holes stay holes.
    #[test]
    fn a_copy_drops_set_id_bits_and_keeps_holes() {
        let temp = tempfile::tempdir().unwrap();
        let (tool, copy) = (temp.path().join("tool"), temp.path().join("copy"));
        std::fs::write(&tool, "#!/bin/sh").unwrap();
        std::fs::set_permissions(&tool, Permissions::from_mode(0o6755)).unwrap();
        copy_file(&tool, &copy, &mut |_, _| true).unwrap();
        assert_eq!(mode(&copy), 0o755);

        let (sparse, copied) = (temp.path().join("sparse"), temp.path().join("copied"));
        let file = File::create(&sparse).unwrap();
        let size = 64 * CHUNK as u64;
        file.set_len(size).unwrap();
        std::os::unix::fs::FileExt::write_all_at(&file, b"middle", size / 2).unwrap();
        drop(file);
        if std::fs::metadata(&sparse).unwrap().blocks() * 512 >= size {
            return; // A file system without holes: nothing to keep.
        }
        copy_file(&sparse, &copied, &mut |_, _| true).unwrap();
        let metadata = std::fs::metadata(&copied).unwrap();
        assert_eq!(metadata.len(), size);
        assert!(metadata.blocks() * 512 < size / 4, "holes kept");
        let mut middle = [0; 6];
        std::os::unix::fs::FileExt::read_exact_at(
            &File::open(&copied).unwrap(),
            &mut middle,
            size / 2,
        )
        .unwrap();
        assert_eq!(&middle, b"middle");
    }

    /// The process's umask (read by setting it back at once).
    fn umask() -> u32 {
        let mask = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o022));
        rustix::process::umask(mask);
        mask.bits()
    }

    #[test]
    fn a_cancelled_copy_leaves_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let (source, copy) = (temp.path().join("a"), temp.path().join("b"));
        std::fs::write(&source, vec![7_u8; 2 * CHUNK]).unwrap();
        let error = copy_file(&source, &copy, &mut |done, _| done == 0).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert!(!copy.exists());
    }

    #[test]
    fn a_move_without_replace_never_touches_the_target() {
        let temp = tempfile::tempdir().unwrap();
        let (a, b) = (temp.path().join("a"), temp.path().join("b"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let error = move_file(&a, &b, false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b");
        move_file(&a, &b, true).unwrap();
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "a");
        let c = temp.path().join("c");
        move_file(&b, &c, false).unwrap();
        assert!(c.exists() && !b.exists());
    }

    #[test]
    fn a_replacement_takes_the_originals_mode() {
        let temp = tempfile::tempdir().unwrap();
        let (original, new) = (temp.path().join("o"), temp.path().join("n"));
        std::fs::write(&original, "old").unwrap();
        std::fs::set_permissions(&original, Permissions::from_mode(0o640)).unwrap();
        std::fs::write(&new, "new").unwrap();
        replace_file(&original, &new).unwrap();
        assert_eq!(std::fs::read_to_string(&original).unwrap(), "new");
        assert_eq!(mode(&original), 0o640);
        assert!(!new.exists());
    }

    #[test]
    fn read_only_takes_every_write_bit_and_gives_the_owners_back() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("f");
        std::fs::write(&file, "").unwrap();
        std::fs::set_permissions(&file, Permissions::from_mode(0o666)).unwrap();
        set_read_only(&file, true).unwrap();
        assert_eq!(mode(&file), 0o444);
        set_read_only(&file, false).unwrap();
        assert_eq!(mode(&file), 0o644);
    }

    #[test]
    fn what_is_read_past_the_cache_is_the_file() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("f");
        std::fs::write(&file, "on disk").unwrap();
        let mut text = String::new();
        open_past_cache(&file)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "on disk");
    }
}
