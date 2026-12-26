//! An encrypted file to a volume that cannot keep it encrypted (FAR's `MCopyEncryptWarn`: Decrypt /
//! Decrypt all / Skip / Skip all / Cancel; U18m). The host claims the loss: EFS itself is not set up by
//! the tests.

use std::fs;

use super::tests::{Script, read, request};
use super::*;

const NAMES: [&str; 3] = ["a.txt", "b.txt", "c.txt"];

/// Three files copied with these replies, each taken as losing its encryption.
fn copied(replies: &[Reply]) -> (tempfile::TempDir, Script, Report) {
    let temp = tempfile::tempdir().unwrap();
    let from = temp.path().join("from");
    let target = temp.path().join("to");
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&target).unwrap();
    for name in NAMES {
        fs::write(from.join(name), name).unwrap();
    }
    let sources: Vec<_> = NAMES.iter().map(|name| from.join(name)).collect();
    let mut host = Script {
        loses_encryption: true,
        ..Script::answering(replies)
    };
    let report = run(&request(&sources, &target, false, Existing::Ask), &mut host);
    (temp, host, report)
}

fn made(temp: &tempfile::TempDir) -> Vec<bool> {
    (NAMES.iter())
        .map(|name| temp.path().join("to").join(name).exists())
        .collect()
}

#[test]
fn each_file_is_asked_about_decrypt_copies_and_skip_leaves_it() {
    let (temp, host, report) = copied(&[
        Reply::once(Answer::Skip),
        Reply::once(Answer::Overwrite),
        Reply::once(Answer::Overwrite),
    ]);
    let asked: Vec<_> = (host.asked.iter())
        .map(|question| match question {
            Question::Decrypt { source } => source.file_name().unwrap(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(asked, NAMES);
    assert_eq!(made(&temp), [false, true, true]);
    assert_eq!(read(&temp.path().join("to").join("b.txt")), "b.txt");
    assert!(report.failures.is_empty(), "{report:?}");
    let finished: Vec<_> = (host.progress.finished.iter())
        .map(|path| path.file_name().unwrap())
        .collect();
    assert_eq!(
        finished,
        ["b.txt", "c.txt"],
        "the skipped one keeps its mark"
    );
}

#[test]
fn decrypt_all_and_skip_all_answer_the_rest() {
    let (temp, host, _) = copied(&[Reply::always(Answer::Overwrite)]);
    assert_eq!(host.asked.len(), 1);
    assert_eq!(made(&temp), [true, true, true]);
    let (temp, host, _) = copied(&[Reply::always(Answer::Skip)]);
    assert_eq!(host.asked.len(), 1);
    assert_eq!(made(&temp), [false, false, false]);
}

#[test]
fn cancel_stops_at_the_first() {
    let (temp, _, report) = copied(&[Reply::once(Answer::Cancel)]);
    assert!(report.cancelled);
    assert_eq!(made(&temp), [false, false, false]);
}

/// The review of U18: FAR's `ShellCopyFile` asks before an append too; Skip leaves the target as it
/// was, Decrypt appends.
#[test]
fn an_append_is_asked_about_too() {
    for (answer, after) in [(Answer::Skip, "old"), (Answer::Overwrite, "oldnew")] {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("a.txt");
        fs::write(&source, "new").unwrap();
        let target = temp.path().join("to");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("a.txt"), "old").unwrap();
        let mut host = Script {
            loses_encryption: true,
            ..Script::answering(&[Reply::once(answer)])
        };
        run(
            &request(
                std::slice::from_ref(&source),
                &target,
                false,
                Existing::Append,
            ),
            &mut host,
        );
        assert!(
            matches!(host.asked[..], [Question::Decrypt { .. }]),
            "{:?}",
            host.asked
        );
        assert_eq!(read(&target.join("a.txt")), after, "{answer:?}");
    }
}

/// A file that is not encrypted is never asked about (the system says so on a real disk).
#[test]
fn a_plain_file_is_not_asked_about() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("plain.txt");
    fs::write(&source, "x").unwrap();
    let target = temp.path().join("to");
    fs::create_dir(&target).unwrap();
    let mut host = Script::default();
    run(
        &request(std::slice::from_ref(&source), &target, false, Existing::Ask),
        &mut host,
    );
    assert!(host.asked.is_empty());
    assert_eq!(read(&target.join("plain.txt")), "x");
}
