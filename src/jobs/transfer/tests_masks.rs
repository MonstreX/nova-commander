//! A target name with `*` or `?` (FAR's `ConvertWildcards`) through the real engine: each source makes
//! its own name, in the source's folder or in the folder typed before the mask; several sources need no
//! folder; names that come out the same are asked about as any existing name.

use std::fs;

use super::tests::{Script, names, read, request};
use super::*;

/// The owner's friend's rename (2026-12-25): F6 on the folder `Crossway` with `*.clear` typed - it was
/// refused with "os error 123" when the mask went to Windows as the name.
#[test]
fn f6_with_star_dot_clear_renames_the_folder_and_says_its_new_name() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("Crossway");
    fs::create_dir_all(folder.join("inside")).unwrap();
    fs::write(folder.join("inside").join("f.txt"), "f").unwrap();
    let mut host = Script::default();
    let report = run(
        &request(
            std::slice::from_ref(&folder),
            &temp.path().join("*.clear"),
            true,
            Existing::Ask,
        ),
        &mut host,
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let renamed = temp.path().join("Crossway.clear");
    assert_eq!(read(&renamed.join("inside").join("f.txt")), "f");
    assert!(!folder.exists());
    assert_eq!(
        report.renamed,
        Some(VfsPath::local(&renamed)),
        "the cursor's"
    );
}

/// FAR's `*.bak` for several files: each its own name beside itself, no folder asked for.
#[test]
fn f5_with_a_mask_copies_each_file_under_its_own_new_name() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("a.txt"), "a").unwrap();
    fs::write(dir.join("b.rs"), "b").unwrap();
    let mut host = Script::default();
    let report = run(
        &request(
            &[dir.join("a.txt"), dir.join("b.rs")],
            &dir.join("*.bak"),
            false,
            Existing::Ask,
        ),
        &mut host,
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(names(dir), ["a.bak", "a.txt", "b.bak", "b.rs"]);
    assert_eq!(
        (read(&dir.join("a.bak")), read(&dir.join("b.bak"))),
        ("a".into(), "b".into())
    );
    assert_eq!(report.renamed, None, "two sources: no cursor's name");
}

/// The folder typed before the mask is kept: `target\*_old` moves `inner` to `target\inner_old`.
#[test]
fn a_mask_after_a_folder_puts_the_new_names_there() {
    let temp = tempfile::tempdir().unwrap();
    let (from, to) = (temp.path().join("from"), temp.path().join("to"));
    fs::create_dir_all(from.join("inner")).unwrap();
    fs::write(from.join("inner").join("x.txt"), "x").unwrap();
    fs::write(from.join("note.txt"), "n").unwrap();
    fs::create_dir(&to).unwrap();
    let mut host = Script::default();
    let report = run(
        &request(
            &[from.join("inner"), from.join("note.txt")],
            &to.join("*_old"),
            true,
            Existing::Ask,
        ),
        &mut host,
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    // `*_` takes the name up to its last `_`: `note.txt` has none, so all of it (Windows' `ren` too).
    assert_eq!(names(&to), ["inner_old", "note.txt_old"]);
    assert_eq!(read(&to.join("inner_old").join("x.txt")), "x");
    assert!(names(&from).is_empty(), "moved");
}

/// Two sources that come out under one name: the second meets the first's copy and is asked about it.
#[test]
fn names_the_mask_makes_alike_are_asked_about_as_any_existing_name() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("a.txt"), "text").unwrap();
    fs::write(dir.join("a.rs"), "rust").unwrap();
    let mut host = Script::answering(&[Reply::once(Answer::Skip)]);
    run(
        &request(
            &[dir.join("a.txt"), dir.join("a.rs")],
            &dir.join("*.bak"),
            false,
            Existing::Ask,
        ),
        &mut host,
    );
    let [Question::Exists { source, target, .. }] = &host.asked[..] else {
        panic!("{:?}", host.asked);
    };
    assert_eq!(source.path, VfsPath::local(dir.join("a.rs")));
    assert_eq!(target.path, VfsPath::local(dir.join("a.bak")));
    assert_eq!(read(&dir.join("a.bak")), "text", "the first stayed");
}

/// A mask that leaves no name (`?` on `.hidden`: it takes no dot) keeps the source's own name in the
/// mask's folder, as FAR's target is the folder then.
#[test]
fn a_mask_that_leaves_no_name_keeps_the_source_s_name_in_its_folder() {
    let temp = tempfile::tempdir().unwrap();
    let (from, to) = (temp.path().join("from"), temp.path().join("to"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir(&to).unwrap();
    fs::write(from.join(".hidden"), "h").unwrap();
    let mut host = Script::default();
    let report = run(
        &request(&[from.join(".hidden")], &to.join("?"), false, Existing::Ask),
        &mut host,
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(names(&to), [".hidden"]);
}

/// Without `*` or `?` the target is a name as before: no mask is read into `[a-c]`.
#[test]
fn a_target_without_star_or_question_mark_is_no_mask() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("a.txt"), "a").unwrap();
    let mut host = Script::default();
    run(
        &request(
            &[dir.join("a.txt")],
            &dir.join("[a-c].txt"),
            true,
            Existing::Ask,
        ),
        &mut host,
    );
    assert_eq!(names(dir), ["[a-c].txt"]);
}
