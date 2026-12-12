//! "Verify the copies" by the server's sum: an upload's and a download's checked without reading the
//! server's file back, a sum that differs failing the copy, the read back where the server counts none
//! or a download went as text; the program's own sums.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::io::Cursor;
use std::rc::Rc;

use super::super::tests::Script;
use super::super::tests_vfs::{clean, copy_into, over};
use super::super::{Answer, Existing, Reply, Request, run};
use super::local_sum;
use crate::vfs::VfsPath;
use crate::vfs::test_tree as tree;
use crate::vfs::transfer_settings::{TextMode, TransferSettings};

const BYTES: &[u8] = b"line one\nline two\n";

fn verified(mut request: Request, text: TextMode) -> Request {
    request.keep.verify = true;
    request.transfer_settings = Some(Box::new(TransferSettings {
        text,
        ..TransferSettings::default()
    }));
    request
}

fn calls(session: &str, call: &str, path: &str) -> usize {
    let line = format!("{call} tree://{session}/{path}");
    tree::log(session)
        .iter()
        .filter(|logged| **logged == line)
        .count()
}

fn uploaded(session: &str, right: bool) -> (tempfile::TempDir, Request) {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("a.txt"), BYTES).unwrap();
    let file = VfsPath::local(temp.path().join("a.txt"));
    let root = tree::root(session);
    tree::sums(session, right);
    (temp, verified(copy_into(&[&file], &root), TextMode::Off))
}

#[test]
fn an_upload_is_checked_by_the_servers_sum_not_read_back() {
    let (_temp, request) = uploaded("sum-up", true);
    clean(&run(&request, &mut Script::default()));
    assert_eq!(tree::read(&tree::root("sum-up").join("a.txt")), BYTES);
    assert_eq!(calls("sum-up", "checksum", "a.txt"), 1);
    assert_eq!(
        calls("sum-up", "open-read", "a.txt"),
        0,
        "nothing read back"
    );
}

#[test]
fn a_sum_that_differs_fails_the_copy_and_takes_it_away() {
    let (_temp, request) = uploaded("sum-wrong", false);
    let mut host = Script {
        replies: VecDeque::from([Reply::once(Answer::Skip)]),
        ..Script::default()
    };
    let report = run(&request, &mut host);
    assert_eq!(report.failures.len(), 1, "{report:?}");
    assert!(report.failures[0].contains("differs"), "{report:?}");
    assert!(!tree::exists(&tree::root("sum-wrong").join("a.txt")));
}

#[test]
fn a_text_upload_is_summed_as_it_was_written() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("t.txt"), b"a\r\nb\r\n").unwrap();
    let file = VfsPath::local(temp.path().join("t.txt"));
    let root = tree::root("sum-text-up");
    tree::sums("sum-text-up", true);
    clean(&run(
        &verified(copy_into(&[&file], &root), TextMode::All),
        &mut Script::default(),
    ));
    // Linux check before alpha.18: the text mode turns lines only where a disk's end otherwise than a
    // server's (`DISK_LINES_DIFFER`, Windows' CR/LF; a Linux disk's LF is the server's, as far2l's), so
    // there the file goes as written; the sum is the written bytes' either way.
    let written: &[u8] = if cfg!(windows) {
        b"a\nb\n"
    } else {
        b"a\r\nb\r\n"
    };
    assert_eq!(tree::read(&root.join("t.txt")), written);
    assert_eq!(calls("sum-text-up", "open-read", "t.txt"), 0);
}

#[test]
fn a_download_is_checked_by_its_sources_sum_unless_it_went_as_text() {
    for (session, text, reads) in [
        ("sum-down", TextMode::Off, 1),
        ("sum-down-text", TextMode::All, 2),
    ] {
        let root = tree::root(session);
        let source = tree::write(&root.join("d.txt"), BYTES);
        tree::sums(session, true);
        let temp = tempfile::tempdir().unwrap();
        let target = VfsPath::local(temp.path());
        clean(&run(
            &verified(copy_into(&[&source], &target), text),
            &mut Script::default(),
        ));
        assert_eq!(calls(session, "open-read", "d.txt"), reads, "{session}");
    }
}

#[test]
fn a_server_without_sums_has_its_copy_read_back() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("a.txt"), BYTES).unwrap();
    let file = VfsPath::local(temp.path().join("a.txt"));
    let root = tree::root("sum-none");
    clean(&run(
        &verified(copy_into(&[&file], &root), TextMode::Off),
        &mut Script::default(),
    ));
    assert_eq!(calls("sum-none", "checksum", "a.txt"), 1);
    assert_eq!(calls("sum-none", "open-read", "a.txt"), 1, "read back");
}

/// A copy between two servers has no disk's side to sum: it is read back, the server never asked for a
/// sum.
#[test]
fn a_copy_between_servers_is_read_back() {
    let session = "sum-between";
    let root = tree::root(session);
    let source = tree::write(&root.join("s.txt"), BYTES);
    let into = tree::dir(&root.join("to"));
    tree::sums(session, true);
    clean(&run(
        &verified(copy_into(&[&source], &into), TextMode::Off),
        &mut Script::default(),
    ));
    assert_eq!(tree::read(&into.join("s.txt")), BYTES);
    assert_eq!(calls(session, "checksum", "to/s.txt"), 0);
    assert_eq!(calls(session, "checksum", "s.txt"), 0);
    assert_eq!(calls(session, "open-read", "to/s.txt"), 1, "read back");
}

/// What an append added is checked by reading it back: the server's sum is of the whole file, not of
/// what came from the source.
#[test]
fn an_append_is_read_back_not_summed() {
    let session = "sum-append";
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("a.txt"), BYTES).unwrap();
    let file = VfsPath::local(temp.path().join("a.txt"));
    let root = tree::root(session);
    let old = tree::write(&root.join("a.txt"), b"old\n");
    tree::sums(session, true);
    let request = verified(
        over(&[&file], &root, false, Existing::Append),
        TextMode::Off,
    );
    clean(&run(&request, &mut Script::default()));
    let mut whole = b"old\n".to_vec();
    whole.extend_from_slice(BYTES);
    assert_eq!(tree::read(&old), whole);
    assert_eq!(calls(session, "checksum", "a.txt"), 0);
    assert_eq!(calls(session, "open-read", "a.txt"), 1, "read back");
}

/// The disk's side summed shows in the progress as Verify's.
#[test]
fn the_disks_sum_shows_as_verified() {
    let (_temp, request) = uploaded("sum-progress", true);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let noted = Rc::clone(&seen);
    let mut host = Script {
        on_progress: Some(Box::new(move |progress| {
            noted.borrow_mut().extend(progress.verified);
        })),
        ..Script::default()
    };
    clean(&run(&request, &mut host));
    assert_eq!(calls("sum-progress", "open-read", "a.txt"), 0);
    let seen = seen.borrow();
    assert!(seen.contains(&(BYTES.len() as u64)), "{seen:?}");
}

#[test]
fn the_programs_sums_are_the_known_ones() {
    let sum = |algorithm: &str, bytes: &[u8]| {
        local_sum(algorithm, &mut Cursor::new(bytes.to_vec()), &mut |_| true).unwrap()
    };
    let empty_256 = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    assert_eq!(sum("SHA-256", b"").as_deref(), Some(empty_256));
    assert_eq!(sum("sha-256", b"").as_deref(), Some(empty_256), "any case");
    let abc_224 = "23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7";
    assert_eq!(sum("SHA-224", b"abc").as_deref(), Some(abc_224));
    assert_eq!(sum("SHA-512", b"abc").map(|sum| sum.len()), Some(128));
    assert_eq!(sum("SHA-384", b"abc").map(|sum| sum.len()), Some(96));
    assert_eq!(sum("MD5", b"abc"), None, "not the program's");
    let stopped = local_sum("SHA-256", &mut Cursor::new(vec![1u8; 10]), &mut |_| false);
    assert!(stopped.is_err());
}
