//! FAR's `CreatePath` before a copy through the real engine: a target typed as a folder is made with the
//! folders above it, the folders missing before a new name are made, a file on the way stops the copy
//! with FAR's "Cannot create the folder", and "File" to FAR's question writes each item under the name.

use std::fs;

use super::tests::{Script, names, read, request};
use super::*;

fn as_folder(mut request: Request, is: TargetIs) -> Request {
    request.target_is = is;
    request
}

/// `newdir\` (FAR: the folder made, the items in it) - a file `newdir` before.
#[test]
fn a_target_typed_as_a_folder_is_made_with_the_folders_above_it() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("a.txt"), "a").unwrap();
    fs::write(dir.join("b.txt"), "b").unwrap();
    let target = dir.join("new").join("deeper");
    let mut host = Script::default();
    let report = run(
        &as_folder(
            request(
                &[dir.join("a.txt"), dir.join("b.txt")],
                &target,
                false,
                Existing::Ask,
            ),
            TargetIs::Folder,
        ),
        &mut host,
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(names(&target), ["a.txt", "b.txt"]);
    assert_eq!(read(&target.join("b.txt")), "b");
}

/// `sub\deeper\x.txt` for one file: the folders made, the file under its new name (an error before).
#[test]
fn the_folders_missing_before_a_new_name_are_made() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("a.txt"), "a").unwrap();
    let target = dir.join("sub").join("deeper").join("x.txt");
    let mut host = Script::default();
    let report = run(
        &request(&[dir.join("a.txt")], &target, true, Existing::Ask),
        &mut host,
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(read(&target), "a");
    assert!(!dir.join("a.txt").exists(), "moved");
    assert!(host.asked.is_empty(), "no question: {:?}", host.asked);
}

/// A mask after a folder that is not there: the folder made, each name made in it.
#[test]
fn a_mask_after_a_missing_folder_makes_the_folder() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("a.txt"), "a").unwrap();
    fs::write(dir.join("b.rs"), "b").unwrap();
    let mut host = Script::default();
    let report = run(
        &request(
            &[dir.join("a.txt"), dir.join("b.rs")],
            &dir.join("backup").join("*.bak"),
            false,
            Existing::Ask,
        ),
        &mut host,
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(names(&dir.join("backup")), ["a.bak", "b.bak"]);
}

/// A file where a folder of the way is to be: FAR's "Cannot create the folder", nothing copied.
#[test]
fn a_file_on_the_way_is_cannot_create_the_folder() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("a.txt"), "a").unwrap();
    fs::write(dir.join("taken"), "a file").unwrap();
    for (target, is) in [
        (dir.join("taken"), TargetIs::Folder),
        (dir.join("taken").join("x.txt"), TargetIs::AsFound),
    ] {
        let mut host = Script::default();
        let report = run(
            &as_folder(
                request(&[dir.join("a.txt")], &target, false, Existing::Ask),
                is,
            ),
            &mut host,
        );
        let [failure] = &report.failures[..] else {
            panic!("{target:?}: {:?}", report.failures);
        };
        assert!(failure.contains("taken"), "{failure}");
        assert!(failure.contains("cannot create the folder"), "{failure}");
        assert_eq!(read(&dir.join("taken")), "a file");
    }
}

/// "File" to FAR's question: several items each written under the one name, the second asked about
/// the first's copy.
#[test]
fn file_to_far_s_question_writes_each_item_under_the_name() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("a.txt"), "a").unwrap();
    fs::write(dir.join("b.txt"), "b").unwrap();
    let mut host = Script::answering(&[Reply::once(Answer::Overwrite)]);
    let report = run(
        &as_folder(
            request(
                &[dir.join("a.txt"), dir.join("b.txt")],
                &dir.join("one"),
                false,
                Existing::Ask,
            ),
            TargetIs::FileName,
        ),
        &mut host,
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(read(&dir.join("one")), "b");
    assert_eq!(host.asked.len(), 1, "{:?}", host.asked);
}

/// Several items for a name not there and no answer (a provider's, say): the old refusal stays.
#[test]
fn several_items_for_a_missing_name_unasked_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("a.txt"), "a").unwrap();
    fs::write(dir.join("b.txt"), "b").unwrap();
    let mut host = Script::default();
    let report = run(
        &request(
            &[dir.join("a.txt"), dir.join("b.txt")],
            &dir.join("none"),
            false,
            Existing::Ask,
        ),
        &mut host,
    );
    assert_eq!(report.failures.len(), 1, "{:?}", report.failures);
    assert!(!dir.join("none").exists());
}
