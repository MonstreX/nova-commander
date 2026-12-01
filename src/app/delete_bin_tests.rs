//! What is asked of the Recycle Bin before the question (split from `delete_tests`, stage review
//! R7L.14 finding 9: that file passed its size).

use crate::vfs::VfsPath;
use crate::vfs::test_tree::{self as tree, file};

#[test]
fn the_recycle_bin_is_asked_for_every_item_not_the_first() {
    let item = |path: VfsPath| crate::jobs::delete::Item {
        path,
        entry: crate::vfs::Entry::default(),
    };
    let session = tree::root("trashall");
    let (a, b) = (file(&session.join("a")), file(&session.join("b")));
    assert!(super::all_can_trash(&[item(a.clone()), item(b)]));
    let nowhere = VfsPath::in_session("nowhereplugin", "x", "/c");
    assert!(
        !super::all_can_trash(&[item(a.clone()), item(nowhere.clone())]),
        "one with no bin: none goes there"
    );
    assert!(!super::all_can_trash(&[item(nowhere), item(a)]));
    assert!(!super::all_can_trash(&[]), "nothing: no bin");
}

#[test]
fn the_shell_is_asked_of_the_first_item_on_a_disk_only() {
    // FAR's `can_recycle` probe before the question (review R1): a file on a disk is the shell's to
    // answer, and the probe leaves it in place; nothing else is asked.
    let item = |path: VfsPath| crate::jobs::delete::Item {
        path,
        entry: crate::vfs::Entry::default(),
    };
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("first.txt");
    std::fs::write(&file, "stay").unwrap();
    let asked = super::first_recyclable(&[item(VfsPath::local(&file))]);
    assert!(asked.is_some(), "the shell answered");
    assert!(file.exists(), "the probe deletes nothing");
    let plugin = VfsPath::in_session("nowhereplugin", "x", "/c");
    assert_eq!(super::first_recyclable(&[item(plugin)]), None);
    assert_eq!(super::first_recyclable(&[]), None);
}

/// Windows' Recycle Bin has a size; the freedesktop Trash renames, so nothing is too big for it.
#[cfg(windows)]
#[test]
fn a_file_bigger_than_its_disks_bin_is_not_recycled() {
    // Review R1, over FAR: the shell says it would recycle such a file and deletes it for good (seen on a
    // 64 MB test disk), so the question says "delete". A folder's size is not known before it.
    let item = |path: &std::path::Path, size: u64, is_dir: bool| crate::jobs::delete::Item {
        path: VfsPath::local(path),
        entry: crate::vfs::Entry {
            size,
            is_dir,
            ..crate::vfs::Entry::default()
        },
    };
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("first.txt");
    std::fs::write(&file, "stay").unwrap();
    // The shell's one answer for every check: it may answer differently from one call to the next.
    let answer = super::first_recyclable(&[item(&file, 4, false)]);
    let probe = answer != Some(false);
    assert_eq!(
        super::disks::recyclable_by(answer, &[item(&file, 4, false)]),
        probe,
        "a small file: the probe's"
    );
    assert!(!super::recyclable(&[
        item(&file, 4, false),
        item(&file, u64::MAX, false)
    ]));
    assert!(!super::disks::recyclable_by(
        Some(true),
        &[item(&file, 4, false), item(&file, u64::MAX, false)]
    ));
    assert_eq!(
        super::disks::recyclable_by(
            answer,
            &[item(&file, 4, false), item(temp.path(), u64::MAX, true)]
        ),
        probe,
        "a folder's size is not asked"
    );
    assert!(file.exists(), "nothing deleted");
}
