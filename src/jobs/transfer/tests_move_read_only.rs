//! A read-only file moved across volumes: its copy made, the source asked about before it is deleted
//! (FAR's `DeleteAfterMove`: Delete / All / Skip / Skip all / Cancel; U18m).

use std::fs;
use std::path::Path;

use super::tests::{Script, read, request};
use super::*;

fn read_only_file(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    let mut permissions = fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(path, permissions).unwrap();
}

/// Two read-only files and a plain one moved across volumes with these replies.
fn moved(replies: &[Reply], ask: bool) -> (tempfile::TempDir, Script, Report) {
    let temp = tempfile::tempdir().unwrap();
    let from = temp.path().join("from");
    let target = temp.path().join("to");
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&target).unwrap();
    read_only_file(&from.join("a.txt"), "a");
    read_only_file(&from.join("b.txt"), "b");
    fs::write(from.join("c.txt"), "c").unwrap();
    let sources: Vec<_> = ["a.txt", "b.txt", "c.txt"]
        .iter()
        .map(|name| from.join(name))
        .collect();
    let mut host = Script {
        cross_volume: true,
        ..Script::answering(replies)
    };
    let mut request = request(&sources, &target, true, Existing::Ask);
    request.ask_read_only = ask;
    let report = run(&request, &mut host);
    (temp, host, report)
}

fn left(temp: &tempfile::TempDir) -> Vec<bool> {
    ["a.txt", "b.txt", "c.txt"]
        .iter()
        .map(|name| temp.path().join("from").join(name).exists())
        .collect()
}

#[test]
fn each_read_only_source_is_asked_about_and_skip_keeps_it() {
    let (temp, host, report) = moved(
        &[Reply::once(Answer::Skip), Reply::once(Answer::Overwrite)],
        true,
    );
    let asked: Vec<_> = (host.asked.iter())
        .map(|question| match question {
            Question::DeleteReadOnly { source } => source.file_name().unwrap(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(asked, ["a.txt", "b.txt"]);
    assert_eq!(left(&temp), [true, false, false], "a skipped stays");
    for name in ["a.txt", "b.txt", "c.txt"] {
        assert_eq!(read(&temp.path().join("to").join(name)), &name[..1]);
    }
    assert!(report.failures.is_empty(), "{report:?}");
    let finished: Vec<_> = (host.progress.finished.iter())
        .map(|path| path.file_name().unwrap())
        .collect();
    assert_eq!(finished, ["b.txt", "c.txt"], "what stayed keeps its mark");
}

#[test]
fn all_deletes_the_rest_without_asking_and_skip_all_keeps_them() {
    let (temp, host, _) = moved(&[Reply::always(Answer::Overwrite)], true);
    assert_eq!(host.asked.len(), 1);
    assert_eq!(left(&temp), [false, false, false]);
    let (temp, host, _) = moved(&[Reply::always(Answer::Skip)], true);
    assert_eq!(host.asked.len(), 1);
    assert_eq!(left(&temp), [true, true, false]);
}

#[test]
fn cancel_stops_and_without_the_confirmation_nothing_is_asked() {
    let (temp, _, _) = moved(&[Reply::once(Answer::Cancel)], true);
    assert_eq!(left(&temp), [true, true, true], "stopped at the first");
    let (temp, host, _) = moved(&[], false);
    assert!(host.asked.is_empty());
    assert_eq!(left(&temp), [false, false, false]);
}

/// The review of U18: FAR asks in `ShellCopy` only, between disks; a plugin's side deletes without the
/// question.
#[test]
fn a_plugin_s_read_only_source_goes_without_the_question() {
    let root = crate::vfs::test_tree::root("move-read-only-plugin");
    let source = crate::vfs::test_tree::read_only(&root.join("a.txt"));
    let temp = tempfile::tempdir().unwrap();
    let mut host = Script::answering(&[Reply::once(Answer::Skip)]);
    let mut request = request(&[], temp.path(), true, Existing::Ask);
    request.sources = vec![source.clone()];
    let report = run(&request, &mut host);
    assert!(report.failures.is_empty(), "{report:?}");
    assert!(host.asked.is_empty(), "{:?}", host.asked);
    assert!(temp.path().join("a.txt").exists());
    assert!(!crate::vfs::test_tree::exists(&source), "moved");
}

/// The review of U18: FAR's `DeleteAfterMove` is called for a moved folder too; a read-only one is
/// asked about, and skipped it stays (empty, its contents moved). A folder's read-only attribute is
/// Windows' own.
#[cfg(windows)]
#[test]
fn a_read_only_folder_is_asked_about_before_it_goes() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("from").join("d");
    let target = temp.path().join("to");
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir_all(&target).unwrap();
    fs::write(folder.join("inner.txt"), "i").unwrap();
    crate::platform::files::set_read_only(&folder, true).unwrap();
    let mut host = Script {
        cross_volume: true,
        ..Script::answering(&[Reply::once(Answer::Skip)])
    };
    let report = run(
        &request(std::slice::from_ref(&folder), &target, true, Existing::Ask),
        &mut host,
    );
    assert!(report.failures.is_empty(), "{report:?}");
    let asked: Vec<_> = (host.asked.iter())
        .map(|question| match question {
            Question::DeleteReadOnly { source } => source.file_name().unwrap(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(asked, ["d"]);
    assert!(folder.exists(), "skipped: the folder stays");
    assert!(!folder.join("inner.txt").exists(), "its contents moved");
    assert_eq!(read(&target.join("d").join("inner.txt")), "i");
    crate::platform::files::set_read_only(&folder, false).unwrap();
}
