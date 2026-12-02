//! What the local provider does for copy and move, on names Windows would take for others.

use std::fs;
use std::io::{ErrorKind, Read, Write};

use super::*;
use crate::vfs::provider_for;

fn in_dir(temp: &tempfile::TempDir, name: &str) -> VfsPath {
    VfsPath::local(temp.path()).join(name)
}

fn on_disk(temp: &tempfile::TempDir, name: &str) -> PathBuf {
    platform::files::exact_path(&temp.path().join(name))
}

fn read(path: &VfsPath) -> Vec<u8> {
    let mut bytes = Vec::new();
    LocalProvider
        .open_read(path)
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

fn write(path: &VfsPath, mode: WriteMode, bytes: &[u8]) -> io::Result<()> {
    let mut output = LocalProvider.open_write(path, mode)?;
    output.write_all(bytes)?;
    output.flush()
}

#[test]
fn the_local_provider_is_what_a_local_path_finds() {
    assert_eq!(
        provider_for(&VfsPath::local("C:\\x")).unwrap().id(),
        LocalProvider.id()
    );
}

#[test]
fn reading_takes_the_exact_name() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(on_disk(&temp, "a "), "spaced").unwrap();
    fs::write(on_disk(&temp, "a"), "plain").unwrap();

    assert_eq!(read(&in_dir(&temp, "a ")), b"spaced");
    assert_eq!(read(&in_dir(&temp, "a")), b"plain");
}

#[test]
fn a_new_file_never_goes_over_an_existing_one() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(on_disk(&temp, "a"), "old").unwrap();

    let error = write(&in_dir(&temp, "a"), WriteMode::New, b"new").unwrap_err();
    assert_eq!(error.kind(), ErrorKind::AlreadyExists);
    assert_eq!(fs::read(on_disk(&temp, "a")).unwrap(), b"old");

    write(&in_dir(&temp, "a."), WriteMode::New, b"dotted").unwrap();
    assert_eq!(fs::read(on_disk(&temp, "a.")).unwrap(), b"dotted");
    assert_eq!(fs::read(on_disk(&temp, "a")).unwrap(), b"old");
}

#[test]
fn appending_writes_after_what_the_file_holds() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(on_disk(&temp, "a"), "old").unwrap();
    write(&in_dir(&temp, "a"), WriteMode::Append, b"+new").unwrap();
    assert_eq!(fs::read(on_disk(&temp, "a")).unwrap(), b"old+new");

    let error = write(&in_dir(&temp, "none"), WriteMode::Append, b"x").unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
}

#[test]
fn a_folder_is_made_under_its_exact_name_and_never_again() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir(on_disk(&temp, "d")).unwrap();

    LocalProvider.make_dir(&in_dir(&temp, "d ")).unwrap();
    assert!(on_disk(&temp, "d ").is_dir());

    let error = LocalProvider.make_dir(&in_dir(&temp, "d")).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::AlreadyExists);
}

#[test]
fn a_rename_replaces_only_when_told_and_only_the_exact_name() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(on_disk(&temp, "from "), "moved").unwrap();
    fs::write(on_disk(&temp, "from"), "stays").unwrap();
    fs::write(on_disk(&temp, "to"), "old").unwrap();
    let (from, to) = (in_dir(&temp, "from "), in_dir(&temp, "to"));

    let error = LocalProvider.rename(&from, &to, false).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::AlreadyExists);
    assert_eq!(fs::read(on_disk(&temp, "to")).unwrap(), b"old");

    LocalProvider.rename(&from, &to, true).unwrap();
    assert_eq!(fs::read(on_disk(&temp, "to")).unwrap(), b"moved");
    assert!(fs::symlink_metadata(on_disk(&temp, "from ")).is_err());
    assert_eq!(fs::read(on_disk(&temp, "from")).unwrap(), b"stays");
}

#[test]
fn a_file_is_read_anywhere_and_its_writer_goes_on_writing() {
    let temp = tempfile::tempdir().unwrap();
    let path = in_dir(&temp, "log.txt");
    write(&path, WriteMode::New, b"0123456789").unwrap();
    let mut file = LocalProvider.open_random(&path).unwrap();
    let mut buf = [0u8; 4];
    assert_eq!(file.read_at(3, &mut buf).unwrap(), 4);
    assert_eq!(&buf, b"3456");
    assert_eq!(file.read_at(8, &mut buf).unwrap(), 2, "short at the end");
    assert_eq!(file.read_at(20, &mut buf).unwrap(), 0, "nothing past it");
    // Open for reading, the file still takes more from its writer.
    write(&path, WriteMode::Append, b"ab").unwrap();
    assert_eq!(file.len().unwrap(), 12);
    assert_eq!(file.read_at(10, &mut buf).unwrap(), 2);
    assert_eq!(&buf[..2], b"ab");
}

/// Review of the Linux implementation B2: a FIFO with no writer is refused before it is opened (the
/// viewer, the editor, quick view and Find would wait on it for ever), and so is a device.
#[cfg(target_os = "linux")]
#[test]
fn a_fifo_and_a_device_are_not_read_as_files() {
    let temp = tempfile::tempdir().unwrap();
    let fifo = in_dir(&temp, "fifo");
    rustix::fs::mknodat(
        rustix::fs::CWD,
        on_disk(&temp, "fifo"),
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    for path in [fifo, VfsPath::local(Path::new("/dev/zero"))] {
        let error = LocalProvider.open_random(&path).err().unwrap();
        assert_eq!(error.kind(), ErrorKind::InvalidInput, "{path}");
        assert!(LocalProvider.open_read(&path).is_err(), "{path}");
    }
}

/// Review of the Linux implementation A5: a name that is no UTF-8 is listed with every byte kept
/// (far2l's escaping), and what is done to the entry is done to it, never to a sibling the lossy name
/// would stand for (`a\u{FFFD}`); its path shown and typed back is it too.
#[cfg(unix)]
#[test]
fn a_name_that_is_no_utf8_is_acted_on_as_itself() {
    use std::os::unix::ffi::OsStrExt;
    let temp = tempfile::tempdir().unwrap();
    let odd = temp.path().join(std::ffi::OsStr::from_bytes(b"a\xFF"));
    let sibling = temp.path().join("a\u{FFFD}");
    fs::write(&odd, b"odd").unwrap();
    fs::write(&sibling, b"sibling").unwrap();
    let folder = VfsPath::local(temp.path());
    let mut names = Vec::new();
    let stop = std::sync::atomic::AtomicBool::new(false);
    LocalProvider
        .list(&folder, &stop, &mut |entry| names.push(entry.name))
        .unwrap();
    names.sort();
    assert_eq!(names, ["a\u{E5CA}ff", "a\u{FFFD}"]);

    let entry = folder.join("a\u{E5CA}ff");
    assert_eq!(entry.as_local(), Some(odd.as_path()));
    assert_eq!(read(&entry), b"odd");
    assert_eq!(
        VfsPath::parse(&entry.to_string()),
        entry,
        "shown and typed back"
    );
    assert_eq!(entry.file_name().as_deref(), Some("a\u{E5CA}ff"));
    LocalProvider.remove(&entry, Removal::File).unwrap();
    assert!(!odd.exists());
    assert_eq!(fs::read(&sibling).unwrap(), b"sibling");
}

/// Review of the Linux implementation D8: a listed entry and one looked at again carry its owner's and
/// group's names (the panels' `O` and `U`), the user's own here.
#[cfg(unix)]
#[test]
fn entries_carry_their_owner_and_group() {
    use std::os::unix::fs::MetadataExt;
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("mine"), b"x").unwrap();
    let mut listed = Vec::new();
    let stop = std::sync::atomic::AtomicBool::new(false);
    LocalProvider
        .list(&VfsPath::local(temp.path()), &stop, &mut |entry| {
            listed.push(entry)
        })
        .unwrap();
    let uid = fs::metadata(temp.path().join("mine")).unwrap().uid();
    let owner = crate::platform::files::file_properties(&temp.path().join("mine"))
        .unwrap()
        .owner
        .unwrap_or_else(|| uid.to_string());
    assert_eq!(listed[0].owner(), owner);
    assert!(!listed[0].group().is_empty());
    let again = LocalProvider.stat(&in_dir(&temp, "mine")).unwrap();
    assert_eq!(
        (again.owner(), again.group()),
        (listed[0].owner(), listed[0].group())
    );
}

/// A folder bigger than the Recycle Bin is told before the shell deletes it for good (review R1's folder
/// case): its files' sizes, its subfolders' too, against the bin's capacity.
#[test]
fn a_folder_fits_the_bin_by_all_its_files_sizes() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("folder");
    fs::create_dir_all(folder.join("inner")).unwrap();
    fs::write(folder.join("a"), [0u8; 600]).unwrap();
    fs::write(folder.join("inner").join("b"), [0u8; 500]).unwrap();
    let go_on = &mut || false;
    assert_eq!(folder_fits(&folder, 1100, go_on), Some(true));
    assert_eq!(
        folder_fits(&folder, 1099, go_on),
        Some(false),
        "the inner folder's file counts"
    );
    assert_eq!(
        folder_fits(&folder.join("a"), 0, go_on),
        Some(true),
        "not a folder: the bin decides"
    );
    let remote = VfsPath::parse("sftp://user@host/x");
    assert_eq!(bin_takes_folder(&remote, go_on), Some(true));
    // Review R1v.7: Esc stops the walk.
    assert_eq!(folder_fits(&folder, 1100, &mut || true), None);
}
