use std::os::unix::fs::PermissionsExt;

use super::*;

/// A device no folder is on: the object is taken for one on another file system than the home's.
const ELSEWHERE: u64 = u64::MAX;

fn device(path: &Path) -> u64 {
    fs::symlink_metadata(path).unwrap().dev()
}

fn info_of(trash: &Path, name: &str) -> String {
    fs::read_to_string(trash.join("info").join(format!("{name}.trashinfo"))).unwrap()
}

/// The `Path=` line's path, unescaped.
fn kept_path(info: &str) -> std::ffi::OsString {
    let line = (info.lines())
        .find_map(|line| line.strip_prefix("Path="))
        .unwrap();
    unescaped(line)
}

fn uid() -> String {
    rustix::process::getuid().as_raw().to_string()
}

#[test]
fn paths_are_kept_escaped_as_the_specification_says() {
    let path = OsStr::new("/home/u/мой файл 100%.txt");
    let text = escaped(path);
    assert!(text.starts_with("/home/u/%D0%BC"), "{text}");
    assert!(text.ends_with("%20100%25.txt"), "{text}");
    assert!(text.is_ascii());
    assert_eq!(unescaped(&text), path);
}

#[test]
fn an_object_on_the_home_s_file_system_goes_to_the_home_trash() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("data/Trash");
    let object = temp.path().join("a b.txt");
    fs::write(&object, "gone").unwrap();
    let trash = trash_for(&home, &object, device(&object), true).unwrap();
    assert!(trash.top.is_none());
    trash.put(&object).unwrap();
    assert!(!object.exists());
    assert_eq!(
        fs::read_to_string(home.join("files/a b.txt")).unwrap(),
        "gone"
    );
    let info = info_of(&home, "a b.txt");
    assert!(info.starts_with("[Trash Info]\n"), "{info}");
    assert_eq!(kept_path(&info), object.as_os_str(), "the whole path");
    let date = (info.lines())
        .find_map(|line| line.strip_prefix("DeletionDate="))
        .unwrap();
    assert_eq!(date.len(), "2004-08-31T22:32:08".len(), "{date}");
    assert_eq!(date.as_bytes()[10], b'T');
    assert_eq!(
        fs::metadata(&home).unwrap().permissions().mode() & 0o777,
        0o700,
        "the user's own"
    );
}

#[test]
fn a_name_taken_in_the_trash_gets_a_number() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("Trash");
    for content in ["first", "second", "third"] {
        let object = temp.path().join("same.txt");
        fs::write(&object, content).unwrap();
        let trash = trash_for(&home, &object, device(&object), true).unwrap();
        trash.put(&object).unwrap();
    }
    let read = |name: &str| fs::read_to_string(home.join("files").join(name)).unwrap();
    assert_eq!(read("same.txt"), "first");
    assert_eq!(read("same.txt.2"), "second");
    assert_eq!(read("same.txt.3"), "third");
    assert_eq!(
        kept_path(&info_of(&home, "same.txt.3")),
        temp.path().join("same.txt").as_os_str()
    );
}

#[test]
fn a_folder_goes_whole_and_a_link_is_not_followed() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("Trash");
    let folder = temp.path().join("folder");
    fs::create_dir_all(folder.join("inner")).unwrap();
    fs::write(folder.join("inner/file.txt"), "x").unwrap();
    let target = temp.path().join("target.txt");
    fs::write(&target, "stays").unwrap();
    let link = temp.path().join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    for object in [&folder, &link] {
        let trash = trash_for(&home, object, device(object), true).unwrap();
        trash.put(object).unwrap();
    }
    assert!(home.join("files/folder/inner/file.txt").exists());
    assert!(
        fs::symlink_metadata(home.join("files/link"))
            .unwrap()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&target).unwrap(), "stays");
}

#[test]
fn a_name_ending_with_a_space_or_a_dot_goes_as_it_is() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("Trash");
    for name in ["x ", "y."] {
        let object = temp.path().join(name);
        fs::write(&object, name).unwrap();
        fs::write(temp.path().join(name.trim_end_matches([' ', '.'])), "kept").unwrap();
        let trash = trash_for(&home, &object, device(&object), true).unwrap();
        trash.put(&object).unwrap();
        assert_eq!(
            fs::read_to_string(home.join("files").join(name)).unwrap(),
            name
        );
        assert_eq!(
            kept_path(&info_of(&home, name)),
            object.as_os_str(),
            "{name:?}"
        );
    }
    assert!(temp.path().join("x").exists() && temp.path().join("y").exists());
}

#[test]
fn an_object_on_another_file_system_goes_to_its_top_folder_s_trash() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home/Trash");
    let object = temp.path().join("x.txt");
    fs::write(&object, "x").unwrap();
    // No folder above is on ELSEWHERE: the object's own folder is the top.
    let trash = trash_for(&home, &object, ELSEWHERE, true).unwrap();
    let own = temp.path().join(format!(".Trash-{}", uid()));
    assert_eq!(trash.folder, own);
    trash.put(&object).unwrap();
    assert!(own.join("files/x.txt").exists());
    assert_eq!(
        kept_path(&info_of(&own, "x.txt")),
        "x.txt",
        "relative to the top"
    );
    assert!(!home.exists(), "the home Trash is not made");
}

#[test]
fn an_administrator_s_sticky_trash_is_taken_and_one_without_the_bit_is_not() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home/Trash");
    let object = temp.path().join("x.txt");
    fs::write(&object, "x").unwrap();
    let shared = temp.path().join(".Trash");
    fs::create_dir(&shared).unwrap();
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o777)).unwrap();
    let trash = trash_for(&home, &object, ELSEWHERE, false).unwrap();
    assert_eq!(trash.folder, temp.path().join(format!(".Trash-{}", uid())));
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o1777)).unwrap();
    let trash = trash_for(&home, &object, ELSEWHERE, true).unwrap();
    assert_eq!(trash.folder, shared.join(uid()));
    trash.put(&object).unwrap();
    assert!(shared.join(uid()).join("files/x.txt").exists());
}

#[test]
fn asking_makes_nothing_and_the_trash_cannot_take_itself() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("Trash");
    let object = temp.path().join("x.txt");
    fs::write(&object, "x").unwrap();
    assert!(trash_for(&home, &object, device(&object), false).is_ok());
    assert!(trash_for(&home, &object, ELSEWHERE, false).is_ok());
    assert_eq!(
        fs::read_dir(temp.path()).unwrap().count(),
        1,
        "no Trash folder made"
    );
    for inside in [
        home.clone(),
        home.join("files/y"),
        temp.path().to_path_buf(),
    ] {
        let refused = trash_for(&home, &inside, device(temp.path()), false);
        assert_eq!(
            refused.err().map(|error| error.kind()),
            Some(io::ErrorKind::InvalidInput),
            "{inside:?}"
        );
    }
}

#[test]
fn a_failed_move_leaves_no_info_file() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("Trash");
    let missing = temp.path().join("missing.txt");
    let trash = trash_for(&home, &missing, device(temp.path()), true).unwrap();
    assert!(trash.put(&missing).is_err());
    assert_eq!(fs::read_dir(home.join("info")).unwrap().count(), 0);
    assert_eq!(fs::read_dir(home.join("files")).unwrap().count(), 0);
}

#[test]
fn relative_missing_and_root_paths_are_refused() {
    assert_eq!(
        object_of(Path::new("relative.txt")).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    let temp = tempfile::tempdir().unwrap();
    assert_eq!(
        object_of(&temp.path().join("missing")).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert_eq!(
        object_of(Path::new("/")).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!(can_recycle(&temp.path().join("missing")), None);
}

/// A name too long for a number and `.trashinfo` beside it is kept cut, on a character's end; its
/// `.trashinfo` names the whole path.
#[test]
fn a_long_name_is_kept_cut() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("Trash");
    let long = format!("{}.txt", "я".repeat(125));
    assert!(long.len() > KEPT_NAME_MAX && long.len() <= NAME_MAX);
    let object = temp.path().join(&long);
    fs::write(&object, "x").unwrap();
    trash_for(&home, &object, device(&object), true)
        .unwrap()
        .put(&object)
        .unwrap();
    let kept: Vec<_> = fs::read_dir(home.join("files"))
        .unwrap()
        .flatten()
        .collect();
    let name = kept[0].file_name().into_string().expect("whole characters");
    assert!(
        name.len() <= KEPT_NAME_MAX && long.starts_with(&name),
        "{name}"
    );
    assert_eq!(kept_path(&info_of(&home, &name)), object.as_os_str());
}

/// What appears under the name between the look and the move is not replaced: the next number.
#[test]
fn a_name_taken_meanwhile_is_not_replaced() {
    let temp = tempfile::tempdir().unwrap();
    let to = temp.path().join("there");
    fs::write(&to, "other's").unwrap();
    let from = temp.path().join("mine");
    fs::write(&from, "mine").unwrap();
    let error = move_no_replace(&from, &to).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&to).unwrap(), "other's");
    assert!(from.exists());
}

/// A mount point is refused before any Trash folder is made; a home through a link is still known for
/// the Trash.
#[test]
fn a_mount_point_is_refused_and_a_linked_home_is_known() {
    if Path::new("/proc").is_dir() {
        let error = object_of(Path::new("/proc")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{error}");
    }
    let temp = tempfile::tempdir().unwrap();
    let real = temp.path().join("real");
    fs::create_dir_all(real.join("Trash/files")).unwrap();
    let linked = temp.path().join("linked");
    std::os::unix::fs::symlink(&real, &linked).unwrap();
    let inside = real.join("Trash/files/x");
    fs::write(&inside, "x").unwrap();
    let (object, device) = object_of(&inside).unwrap();
    let refused = trash_for(&linked.join("Trash"), &object, device, false);
    assert_eq!(
        refused.err().map(|error| error.kind()),
        Some(io::ErrorKind::InvalidInput)
    );
}

/// Review of the Linux implementation A7 as root itself (`tmp/e2e/linux_test_root.sh`): the helper
/// acting for a user puts the object into that user's Trash, and every folder and info file it makes
/// there is theirs, in the home Trash (the folders above it too) and in a top folder's `.Trash-$uid`.
#[test]
fn as_root_for_a_user_the_trash_and_what_is_made_in_it_are_theirs() {
    if !rustix::process::geteuid().is_root() {
        return;
    }
    let user = User {
        uid: 65532,
        gid: Some(65532),
        given: true,
    };
    let owner = |path: &Path| {
        let own = fs::symlink_metadata(path).unwrap();
        (own.uid(), own.gid())
    };
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home/.local/share/Trash");
    fs::create_dir(temp.path().join("home")).unwrap();
    let object = temp.path().join("deleted.txt");
    fs::write(&object, "gone").unwrap();
    let trash = trash_for_user(user, &home, &object, device(&object), true).unwrap();
    trash.put(&object).unwrap();
    assert!(home.join("files/deleted.txt").exists() && !object.exists());
    let made = [
        temp.path().join("home/.local"),
        temp.path().join("home/.local/share"),
        home.clone(),
        home.join("files"),
        home.join("info"),
        home.join("info/deleted.txt.trashinfo"),
    ];
    for path in &made {
        assert_eq!(owner(path), (65532, 65532), "{}", path.display());
    }
    assert_eq!(
        owner(&temp.path().join("home")),
        (0, 0),
        "the home as it was"
    );

    let other = temp.path().join("other.txt");
    fs::write(&other, "gone").unwrap();
    let trash = trash_for_user(user, &home, &other, ELSEWHERE, true).unwrap();
    trash.put(&other).unwrap();
    let own = temp.path().join(".Trash-65532");
    assert!(own.join("files/other.txt").exists());
    for path in [own.clone(), own.join("info/other.txt.trashinfo")] {
        assert_eq!(owner(&path), (65532, 65532), "{}", path.display());
    }
}

/// Stage review R7L.14, finding 4: a Trash folder's name taken meanwhile by a link (or anything not a
/// folder of the user's) is refused, not made into.
#[test]
fn a_trash_folder_whose_name_is_a_link_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let elsewhere = temp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    let trash = temp.path().join(".Trash-test");
    std::os::unix::fs::symlink(&elsewhere, &trash).unwrap();
    let user = User {
        uid: rustix::process::getuid().as_raw(),
        gid: None,
        given: false,
    };
    assert!(make_folder(&trash, false, user).is_err());
    assert!(!elsewhere.join("files").exists() && !elsewhere.join("info").exists());
    let own = temp.path().join(".Trash-own");
    make_folder(&own, false, user).unwrap();
    make_folder(&own, false, user).unwrap();
    assert!(own.join("files").is_dir() && own.join("info").is_dir());
}
