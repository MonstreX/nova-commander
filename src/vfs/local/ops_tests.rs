use super::*;

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn make_tree(root: &Path) -> PathBuf {
    let tree = root.join("tree");
    fs::create_dir_all(tree.join("inner")).unwrap();
    fs::write(tree.join("top.txt"), "top").unwrap();
    fs::write(tree.join("inner").join("deep.txt"), "deep").unwrap();
    tree
}

/// Directory junctions need no special privileges, unlike symbolic links.
fn make_junction(link: &Path, target: &Path) {
    let junction = platform::files::NewLink::Junction;
    platform::files::make_link(junction, target, link).unwrap();
}

fn entry_count(dir: &Path) -> usize {
    fs::read_dir(dir).unwrap().count()
}

#[test]
fn make_dir_creates_directory_and_refuses_existing() {
    let temp = tempfile::tempdir().unwrap();
    let created = make_dir(temp.path(), "  new  ").unwrap();
    assert!(created.is_dir());
    assert_eq!(created, temp.path().join("new"));

    let error = make_dir(temp.path(), "new").unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
}

#[test]
fn make_dir_keeps_a_last_dot_and_never_takes_a_sibling_for_the_name() {
    let temp = tempfile::tempdir().unwrap();
    let exact = |name: &str| platform::files::exact_path(&temp.path().join(name));
    fs::create_dir(exact("d")).unwrap();

    make_dir(temp.path(), "d.").unwrap();

    assert!(exact("d.").is_dir(), "created under its own name");
    assert!(exact("d").is_dir());
    assert_eq!(entry_count(temp.path()), 2);
}

#[test]
fn write_atomic_saves_the_exact_name_and_leaves_the_sibling_alone() {
    let temp = tempfile::tempdir().unwrap();
    let exact = |name: &str| platform::files::exact_path(&temp.path().join(name));
    fs::write(exact("a "), "spaced").unwrap();
    fs::write(exact("a"), "plain").unwrap();

    write_atomic(&temp.path().join("a "), b"new").unwrap();

    assert_eq!(read(&exact("a ")), "new");
    assert_eq!(read(&exact("a")), "plain");
    assert_eq!(entry_count(temp.path()), 2, "no temporary file stays");
}

#[test]
fn make_dir_rejects_empty_name() {
    let temp = tempfile::tempdir().unwrap();
    let error = make_dir(temp.path(), "   ").unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

/// Windows' own behaviour (its drives, cmd, names and links): not Linux's.
#[cfg(windows)]
#[test]
fn remove_refuses_roots_before_any_disk_access() {
    // A drive letter that is not mounted: even a broken root check could not delete anything.
    let mounted: Vec<char> = crate::platform::volumes::volume_roots()
        .iter()
        .filter_map(|root| root.letter)
        .collect();
    let unmounted = ('D'..='Z')
        .find(|letter| !mounted.contains(letter))
        .map(|letter| format!("{letter}:\\"))
        .unwrap();

    for how in [Removal::File, Removal::EmptyDir, Removal::Trash] {
        let error = remove(Path::new(&unmounted), how).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }
}

#[test]
fn remove_takes_a_file_and_an_empty_folder_and_refuses_a_full_one() {
    let temp = tempfile::tempdir().unwrap();
    let tree = make_tree(temp.path());
    let error = remove(&tree, Removal::EmptyDir).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::DirectoryNotEmpty);
    assert_eq!(read(&tree.join("top.txt")), "top");
    assert!(
        remove(&tree, Removal::File).is_err(),
        "a folder is not a file"
    );

    remove(&tree.join("inner").join("deep.txt"), Removal::File).unwrap();
    remove(&tree.join("inner"), Removal::EmptyDir).unwrap();

    assert!(!tree.join("inner").exists());
    assert!(tree.join("top.txt").exists());
}

#[test]
fn remove_deletes_read_only_files_and_folders() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("ro.txt");
    fs::write(&file, "x").unwrap();
    platform::files::set_read_only(&file, true).unwrap();
    let dir = temp.path().join("ro-dir");
    fs::create_dir(&dir).unwrap();
    platform::files::set_read_only(&dir, true).unwrap();

    remove(&file, Removal::File).unwrap();
    remove(&dir, Removal::EmptyDir).unwrap();

    assert!(!file.exists());
    assert!(!dir.exists());
}

#[test]
fn remove_takes_the_name_exactly_never_a_sibling_without_its_last_space_or_dot() {
    let temp = tempfile::tempdir().unwrap();
    let exact = |name: &str| platform::files::exact_path(&temp.path().join(name));
    fs::write(exact("a "), "spaced").unwrap();
    fs::write(exact("a"), "plain").unwrap();
    fs::write(exact("b."), "dotted").unwrap();
    fs::write(exact("b"), "plain").unwrap();
    platform::files::set_read_only(&exact("b"), true).unwrap();
    fs::create_dir(exact("d ")).unwrap();
    fs::create_dir(exact("d")).unwrap();

    remove(&temp.path().join("a "), Removal::File).unwrap();
    remove(&temp.path().join("b."), Removal::File).unwrap();
    remove(&temp.path().join("d "), Removal::EmptyDir).unwrap();

    assert!(fs::symlink_metadata(exact("a ")).is_err());
    assert_eq!(read(&exact("a")), "plain");
    assert!(fs::symlink_metadata(exact("b.")).is_err());
    assert_eq!(read(&exact("b")), "plain");
    assert!(
        fs::metadata(exact("b")).unwrap().permissions().readonly(),
        "the sibling keeps its read-only attribute"
    );
    platform::files::set_read_only(&exact("b"), false).unwrap();
    assert!(fs::symlink_metadata(exact("d ")).is_err());
    assert!(exact("d").is_dir());
}

/// Windows' shell drops such ends; the freedesktop Trash renames the object as it is.
#[cfg(windows)]
#[test]
fn the_recycle_bin_is_refused_a_name_it_would_take_for_another() {
    let temp = tempfile::tempdir().unwrap();
    let exact = platform::files::exact_path(&temp.path().join("x "));
    fs::write(&exact, "x").unwrap();
    let error = remove(&temp.path().join("x "), Removal::Trash).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidFilename);
    assert!(exact.exists());
    fs::remove_file(&exact).unwrap();
    // Inside such a folder too.
    let folder = platform::files::exact_path(&temp.path().join("d "));
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("f.txt"), "x").unwrap();
    let inside = temp.path().join("d ").join("f.txt");
    let error = remove(&inside, Removal::Trash).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidFilename);
    assert!(folder.join("f.txt").exists());
}

#[test]
fn remove_takes_a_junction_and_keeps_its_target() {
    let temp = tempfile::tempdir().unwrap();
    let tree = make_tree(temp.path());
    let link = temp.path().join("link");
    make_junction(&link, &tree);

    remove(&link, Removal::EmptyDir).unwrap();

    assert!(fs::symlink_metadata(&link).is_err());
    assert_eq!(read(&tree.join("inner").join("deep.txt")), "deep");
}

#[test]
fn remove_of_a_missing_path_reports_not_found() {
    let temp = tempfile::tempdir().unwrap();
    for how in [Removal::File, Removal::EmptyDir, Removal::Trash] {
        let error = remove(&temp.path().join("missing"), how).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound, "{how:?}: {error}");
    }
}

#[test]
fn write_atomic_replaces_content_and_leaves_no_temp_file() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("doc.txt");
    fs::write(&path, "old").unwrap();

    write_atomic(&path, b"new").unwrap();

    assert_eq!(read(&path), "new");
    assert_eq!(entry_count(temp.path()), 1);
}

#[test]
fn write_atomic_creates_missing_file() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("fresh.txt");

    write_atomic(&path, b"data").unwrap();

    assert_eq!(read(&path), "data");
}

#[test]
fn write_atomic_never_touches_a_foreign_file_with_the_temp_name() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("doc.txt");
    fs::write(&path, "old").unwrap();
    let foreign = temp_candidate(&path, 0).unwrap();
    fs::write(&foreign, "someone else's").unwrap();

    write_atomic(&path, b"new").unwrap();

    assert_eq!(read(&path), "new");
    assert_eq!(read(&foreign), "someone else's");
    assert_eq!(entry_count(temp.path()), 2);
}

#[cfg(windows)]
#[test]
fn failed_write_atomic_keeps_old_content_and_cleans_up() {
    use std::os::windows::fs::OpenOptionsExt;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("locked.txt");
    fs::write(&path, "old").unwrap();
    // Another program holding the file without sharing makes the final rename fail.
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();

    let result = write_atomic(&path, b"new");
    drop(lock);

    assert!(result.is_err());
    assert_eq!(read(&path), "old");
    assert_eq!(entry_count(temp.path()), 1);
}
