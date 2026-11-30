use super::*;
use std::fs;
use std::os::unix::fs::symlink;

fn anyone(_owner: u32) -> bool {
    true
}

/// The test's own links taken for another user's (root's still trusted): as root sees a stranger's.
fn not_mine(owner: u32) -> bool {
    owner != rustix::process::getuid().as_raw()
}

fn kind_at(at: &Pinned) -> Option<FileType> {
    rustix::fs::statat(&at.dir, &at.name, AtFlags::SYMLINK_NOFOLLOW)
        .ok()
        .map(|own| FileType::from_raw_mode(own.st_mode))
}

#[test]
fn a_path_is_walked_to_its_folder_and_last_name() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join("a/b")).unwrap();
    fs::write(temp.path().join("a/b/f"), b"x").unwrap();
    let at = walk(&temp.path().join("a/b/f"), false, &anyone).unwrap();
    assert_eq!(at.name, "f");
    assert_eq!(kind_at(&at), Some(FileType::RegularFile));
    rustix::fs::unlinkat(&at.dir, &at.name, AtFlags::empty()).unwrap();
    assert!(!temp.path().join("a/b/f").exists());
    let error = walk(Path::new("a/b"), false, &anyone).err().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "not a full path");
}

/// Stage review R7L.14, finding 8: `/`, a link to it and `a/..` end at a folder walked to, which is the
/// object (as root a Trash of what is under `/`, Ctrl+A on a link to `/`, failed).
#[test]
fn a_path_that_ends_at_a_folder_walked_to_is_that_folder() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join("a")).unwrap();
    symlink("/", temp.path().join("to-root")).unwrap();
    let identity = |path: &Path| {
        let own = rustix::fs::stat(path).unwrap();
        (own.st_dev, own.st_ino)
    };
    for (path, wanted) in [
        (PathBuf::from("/"), PathBuf::from("/")),
        (temp.path().join("to-root"), PathBuf::from("/")),
        (temp.path().join("a/.."), temp.path().to_path_buf()),
    ] {
        let at = walk(&path, true, &anyone).unwrap();
        assert_eq!(at.name, ".", "{}", path.display());
        let own = rustix::fs::statat(&at.dir, &at.name, AtFlags::empty()).unwrap();
        assert_eq!(
            (own.st_dev, own.st_ino),
            identity(&wanted),
            "{}",
            path.display()
        );
    }
}

/// Review of the Linux implementation C3: a folder of the job swapped for a link to somewhere else is
/// not gone through as root, unless the link is root's or the user's own.
#[test]
fn a_link_on_the_way_is_followed_only_when_its_owner_is_trusted() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join("job")).unwrap();
    fs::create_dir_all(temp.path().join("outside")).unwrap();
    fs::write(temp.path().join("outside/secret"), b"keep").unwrap();
    // The job's `sub` was a folder when it was listed; it is a link now.
    symlink(temp.path().join("outside"), temp.path().join("job/sub")).unwrap();
    let path = temp.path().join("job/sub/secret");

    let error = walk(&path, false, &not_mine).err().unwrap();
    assert!(error.to_string().contains("another user"), "{error}");
    assert!(object_trusting(&path, &not_mine).is_err());
    assert_eq!(
        fs::read(temp.path().join("outside/secret")).unwrap(),
        b"keep"
    );

    let at = walk(&path, false, &anyone).unwrap();
    assert_eq!(
        kind_at(&at),
        Some(FileType::RegularFile),
        "a trusted link is followed"
    );
}

#[test]
fn the_last_name_is_followed_only_when_asked() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("file"), b"x").unwrap();
    symlink("file", temp.path().join("link")).unwrap();
    let link = temp.path().join("link");
    let at = walk(&link, false, &not_mine).unwrap();
    assert_eq!(kind_at(&at), Some(FileType::Symlink), "the link itself");
    let object = object_trusting(&link, &anyone).unwrap();
    let kind = FileType::from_raw_mode(rustix::fs::fstat(&object).unwrap().st_mode);
    assert_eq!(kind, FileType::RegularFile, "what it leads to");
    assert!(object_trusting(&link, &not_mine).is_err());
    assert_eq!(fs::read(through(&object, &link)).unwrap(), b"x");
}

#[test]
fn a_loop_of_links_ends() {
    let temp = tempfile::tempdir().unwrap();
    symlink("b", temp.path().join("a")).unwrap();
    symlink("a", temp.path().join("b")).unwrap();
    let error = walk(&temp.path().join("a/x"), false, &anyone)
        .err()
        .unwrap();
    assert_eq!(error.raw_os_error(), Some(Errno::LOOP.raw_os_error()));
}

#[test]
fn links_are_removed_as_links_and_folders_made_once() {
    let temp = tempfile::tempdir().unwrap();
    let (file, folder) = (temp.path().join("file"), temp.path().join("folder"));
    fs::write(&file, b"x").unwrap();
    fs::create_dir(&folder).unwrap();
    symlink(&file, temp.path().join("to_file")).unwrap();
    symlink(&folder, temp.path().join("to_folder")).unwrap();

    remove_file(&temp.path().join("to_file")).unwrap();
    remove_empty_dir(&temp.path().join("to_folder")).unwrap();
    assert!(
        file.exists() && folder.exists(),
        "what the links led to stays"
    );
    assert!(fs::symlink_metadata(temp.path().join("to_file")).is_err());
    assert!(fs::symlink_metadata(temp.path().join("to_folder")).is_err());

    let made = temp.path().join("made");
    create_dir(&made).unwrap();
    assert!(made.is_dir());
    let error = create_dir(&made).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    remove_empty_dir(&made).unwrap();
    remove_empty_dir(&folder).unwrap();
    remove_file(&file).unwrap();
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

/// Review C3: Ctrl+A's new link target replaces a link only; a file put in its place stays as it is.
#[test]
fn modify_link_changes_a_link_and_never_replaces_a_file() {
    let temp = tempfile::tempdir().unwrap();
    let link = temp.path().join("link");
    symlink("a", &link).unwrap();
    modify_link(&link, "b").unwrap();
    assert_eq!(fs::read_link(&link).unwrap(), Path::new("b"));
    assert_eq!(
        fs::read_dir(temp.path()).unwrap().count(),
        1,
        "no passing name left"
    );

    let file = temp.path().join("file");
    fs::write(&file, b"keep").unwrap();
    let error = modify_link(&file, "b").unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(fs::read(&file).unwrap(), b"keep");
    assert_eq!(
        fs::read_dir(temp.path()).unwrap().count(),
        2,
        "no passing name left"
    );
}

/// Review C3 as root itself (run by `tmp/e2e/linux_test_root.sh`; a user cannot give a link away, so
/// elsewhere there is nothing to check): a folder swapped for another user's link is no way to what it
/// leads to for a removal, a new folder or a change; the user's own link (the one helped) still is.
#[test]
fn as_root_a_stranger_s_link_on_the_way_is_not_followed() {
    if !as_root() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join("job")).unwrap();
    fs::create_dir_all(temp.path().join("outside")).unwrap();
    fs::write(temp.path().join("outside/secret"), b"keep").unwrap();
    let sub = temp.path().join("job/sub");
    symlink(temp.path().join("outside"), &sub).unwrap();
    let stranger = rustix::fs::Uid::from_raw(65534);
    rustix::fs::chownat(CWD, &sub, Some(stranger), None, AtFlags::SYMLINK_NOFOLLOW).unwrap();

    let secret = sub.join("secret");
    assert!(remove_file(&secret).is_err());
    assert!(create_dir(&sub.join("made")).is_err());
    assert!(crate::platform::files::set_mode(&secret, 0o666).is_err());
    let outside = temp.path().join("outside/secret");
    assert_eq!(fs::read(&outside).unwrap(), b"keep");
    assert!(!temp.path().join("outside/made").exists());
    let mode =
        std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&outside).unwrap().permissions());
    assert_ne!(mode & 0o777, 0o666);

    act_for(65534);
    remove_file(&secret).unwrap();
    act_for(NOBODY);
    assert!(
        !outside.exists(),
        "the helped user's link is theirs to follow"
    );
}

/// Review C3 as root, the helper's copy, move and links: nothing is made in, taken from or moved out
/// of what another user's link on the way leads to. (A user of its own, so the test above telling
/// the helper whom it acts for changes nothing here.)
#[test]
fn as_root_copies_moves_and_links_do_not_go_through_a_stranger_s_link() {
    use crate::platform::files::{NewLink, copy_file, copy_link, make_link, move_file};
    if !as_root() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    for folder in ["job", "outside", "mine"] {
        fs::create_dir_all(temp.path().join(folder)).unwrap();
    }
    fs::write(temp.path().join("outside/secret"), b"keep").unwrap();
    fs::write(temp.path().join("mine/file"), b"mine").unwrap();
    symlink("file", temp.path().join("mine/link")).unwrap();
    let sub = temp.path().join("job/sub");
    symlink(temp.path().join("outside"), &sub).unwrap();
    let stranger = rustix::fs::Uid::from_raw(65533);
    rustix::fs::chownat(CWD, &sub, Some(stranger), None, AtFlags::SYMLINK_NOFOLLOW).unwrap();
    let (mine, secret) = (temp.path().join("mine/file"), sub.join("secret"));

    assert!(copy_file(&mine, &sub.join("copy"), &mut |_, _| true).is_err());
    assert!(copy_file(&secret, &temp.path().join("mine/taken"), &mut |_, _| true).is_err());
    assert!(move_file(&mine, &sub.join("moved"), false).is_err());
    assert!(move_file(&secret, &temp.path().join("mine/moved"), true).is_err());
    assert!(make_link(NewLink::Symbolic, &mine, &sub.join("link")).is_err());
    assert!(make_link(NewLink::Hard, &secret, &temp.path().join("mine/hard")).is_err());
    assert!(copy_link(&temp.path().join("mine/link"), &sub.join("link")).is_err());
    let mut outside: Vec<_> = fs::read_dir(temp.path().join("outside"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    outside.sort();
    assert_eq!(outside, ["secret"], "nothing made or taken there");
    let mut mine: Vec<_> = fs::read_dir(temp.path().join("mine"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    mine.sort();
    assert_eq!(mine, ["file", "link"], "nothing taken from there");
}

/// Stage review R7L.14, finding 2, as root (`tmp/e2e/linux_test_root.sh`): the program's own acts by
/// path - a file written over, a mode, an owner, the rights kept, a saved file put in place - never go
/// through another user's link put where the copy is (mallory's `out/t` to a system file).
#[test]
fn as_root_the_programs_own_acts_do_not_go_through_a_stranger_s_link() {
    use crate::platform::files::{
        SecurityDescriptor, apply_kept, copy_folder_attributes, copy_owner, open_to_overwrite,
        replace_file, reset_security,
    };
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    if !as_root() {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join("out")).unwrap();
    let system = temp.path().join("system");
    fs::write(&system, b"keep").unwrap();
    fs::set_permissions(&system, fs::Permissions::from_mode(0o600)).unwrap();
    let link = temp.path().join("out/t");
    symlink(&system, &link).unwrap();
    let stranger = rustix::fs::Uid::from_raw(65532);
    rustix::fs::chownat(CWD, &link, Some(stranger), None, AtFlags::SYMLINK_NOFOLLOW).unwrap();
    let mine = temp.path().join("mine");
    fs::write(&mine, b"copy").unwrap();
    rustix::fs::chown(&mine, Some(stranger), None).unwrap();

    assert!(open_to_overwrite(&link).is_err());
    assert!(reset_security(&link).is_err());
    assert!(copy_folder_attributes(temp.path(), &link).is_err());
    assert!(copy_owner(&mine, &link).is_err());
    let security = SecurityDescriptor(vec![65532, 65532, 0o777]);
    assert!(apply_kept(&link, Some(&security), None).rights.is_err());
    assert!(replace_file(&mine, &link).is_err());
    let after = fs::metadata(&system).unwrap();
    assert_eq!(fs::read(&system).unwrap(), b"keep");
    assert_eq!((after.mode() & 0o7777, after.uid()), (0o600, 0));
}
