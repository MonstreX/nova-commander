//! Names Windows drops the end of (a trailing space or dot): copy, move and overwrite take the exact
//! name, never its sibling, on a disk and behind a provider.

use std::fs;

use super::tests::Script;
use super::tests_vfs::{clean, copy_into, exact_in, local_in, over, siblings};
use super::*;
use crate::vfs::test_tree as tree;

#[test]
fn a_copy_takes_the_exact_name_and_keeps_it() {
    for (from, plain) in [("a ", "a"), ("b.", "b")] {
        let (temp, target) = siblings(from, plain);

        let request = copy_into(&[&local_in(temp.path(), from)], &VfsPath::local(&target));
        clean(&run(&request, &mut Script::default()));

        assert_eq!(fs::read(exact_in(&target, from)).unwrap(), b"exact");
        assert!(
            fs::symlink_metadata(exact_in(&target, plain)).is_err(),
            "{from:?} did not become {plain:?}"
        );
    }
}

#[test]
fn a_move_takes_the_exact_name_and_leaves_the_sibling() {
    let (temp, target) = siblings("a ", "a");

    let request = over(
        &[&local_in(temp.path(), "a ")],
        &VfsPath::local(&target),
        true,
        Existing::Ask,
    );
    clean(&run(&request, &mut Script::default()));

    assert_eq!(fs::read(exact_in(&target, "a ")).unwrap(), b"exact");
    assert!(fs::symlink_metadata(exact_in(temp.path(), "a ")).is_err());
    assert_eq!(fs::read(exact_in(temp.path(), "a")).unwrap(), b"plain");
}

#[test]
fn a_move_across_volumes_deletes_the_exact_source() {
    let (temp, target) = siblings("a ", "a");
    let mut host = Script {
        cross_volume: true,
        ..Script::default()
    };

    let request = over(
        &[&local_in(temp.path(), "a ")],
        &VfsPath::local(&target),
        true,
        Existing::Ask,
    );
    clean(&run(&request, &mut host));

    assert!(fs::symlink_metadata(exact_in(temp.path(), "a ")).is_err());
    assert_eq!(fs::read(exact_in(temp.path(), "a")).unwrap(), b"plain");
}

#[test]
fn an_existing_sibling_is_not_taken_for_the_target() {
    let (temp, target) = siblings("a ", "a");
    fs::write(exact_in(&target, "a"), "keep").unwrap();

    // No question: `a ` does not exist there.
    let request = copy_into(&[&local_in(temp.path(), "a ")], &VfsPath::local(&target));
    clean(&run(&request, &mut Script::default()));

    assert_eq!(fs::read(exact_in(&target, "a ")).unwrap(), b"exact");
    assert_eq!(fs::read(exact_in(&target, "a")).unwrap(), b"keep");
}

#[test]
fn a_file_is_not_its_sibling_when_copied_onto_that_name() {
    let (temp, _) = siblings("a ", "a");
    let mut host = Script::answering(&[Reply::once(Answer::Overwrite)]);

    let source = local_in(temp.path(), "a ");
    clean(&run(
        &copy_into(&[&source], &local_in(temp.path(), "a")),
        &mut host,
    ));

    assert_eq!(
        host.asked.len(),
        1,
        "the other file exists: {:?}",
        host.asked
    );
    assert_eq!(fs::read(exact_in(temp.path(), "a")).unwrap(), b"exact");
    assert_eq!(fs::read(exact_in(temp.path(), "a ")).unwrap(), b"exact");
}

#[test]
fn an_overwrite_replaces_the_exact_name_and_leaves_no_temporary_file() {
    let (temp, target) = siblings("a ", "a");
    fs::write(exact_in(&target, "a "), "old").unwrap();
    fs::write(exact_in(&target, "a"), "keep").unwrap();

    let request = over(
        &[&local_in(temp.path(), "a ")],
        &VfsPath::local(&target),
        false,
        Existing::Overwrite,
    );
    clean(&run(&request, &mut Script::default()));

    assert_eq!(fs::read(exact_in(&target, "a ")).unwrap(), b"exact");
    assert_eq!(fs::read(exact_in(&target, "a")).unwrap(), b"keep");
    assert_eq!(fs::read_dir(&target).unwrap().count(), 2);
}

#[test]
fn a_folder_keeps_its_exact_name_and_what_is_inside_is_found() {
    let temp = tempfile::tempdir().unwrap();
    let folder = exact_in(temp.path(), "d.");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("f "), "inside").unwrap();
    fs::create_dir(exact_in(temp.path(), "d")).unwrap();
    let target = temp.path().join("target");
    fs::create_dir(&target).unwrap();

    let request = copy_into(&[&local_in(temp.path(), "d.")], &VfsPath::local(&target));
    clean(&run(&request, &mut Script::default()));

    assert_eq!(
        fs::read(exact_in(&target, "d.").join("f ")).unwrap(),
        b"inside"
    );
    assert!(fs::symlink_metadata(exact_in(&target, "d")).is_err());
}

#[test]
fn an_exact_name_goes_to_a_provider_and_back_unchanged() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(exact_in(temp.path(), "a "), "exact").unwrap();
    let root = tree::root("exact-names");

    let request = copy_into(&[&local_in(temp.path(), "a ")], &root);
    clean(&run(&request, &mut Script::default()));
    let on_tree = root.join("a ");
    assert_eq!(tree::read(&on_tree), b"exact");

    let back = temp.path().join("back");
    fs::create_dir(&back).unwrap();
    clean(&run(
        &copy_into(&[&on_tree], &VfsPath::local(&back)),
        &mut Script::default(),
    ));
    assert_eq!(fs::read(exact_in(&back, "a ")).unwrap(), b"exact");
}
