//! A server's copy through `.filepart`: taken up where an earlier one ended, both ways; kept when the
//! copy fails, started over when it cannot be the start; none for text, for a small file under the
//! threshold or with resume off; a replacement through it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::rc::Rc;

use super::super::tests::Script;
use super::super::tests_vfs::{clean, copy_into, over};
use super::super::{Answer, Existing, Reply, Request, run};
use crate::vfs::VfsPath;
use crate::vfs::test_tree as tree;
use crate::vfs::transfer_settings::{Resume, TextMode, TransferSettings};

const WHOLE: &[u8] = b"0123456789abcdef";

fn resuming(mut request: Request, resume: Resume) -> Request {
    request.transfer_settings = Some(Box::new(TransferSettings {
        resume,
        ..TransferSettings::default()
    }));
    request
}

fn local_file(temp: &tempfile::TempDir, name: &str, bytes: &[u8]) -> VfsPath {
    fs::write(temp.path().join(name), bytes).unwrap();
    VfsPath::local(temp.path().join(name))
}

/// U5 review: a server's `x` beside a real `x.filepart` both come down whole, `x.filepart`'s copy never
/// taken for an earlier copy of `x`.
#[test]
fn a_real_filepart_beside_its_file_is_a_file_of_its_own() {
    let root = tree::root("resume-sibling");
    let sibling = tree::write(&root.join("x.filepart"), b"01");
    let file = tree::write(&root.join("x"), WHOLE);
    let temp = tempfile::tempdir().unwrap();
    let into = VfsPath::local(temp.path());
    // `x.filepart` first (a listing's order may give it so), then `x`.
    for source in [&sibling, &file] {
        let request = resuming(copy_into(&[source], &into), Resume::On);
        clean(&run(&request, &mut Script::default()));
    }
    assert_eq!(fs::read(temp.path().join("x")).unwrap(), WHOLE);
    assert_eq!(fs::read(temp.path().join("x.filepart")).unwrap(), b"01");
}

/// U5 review: a name whose UTF-8 bytes leave no room for `.filepart` (a server's 255) goes straight to
/// it, the `.filepart` the server holds under it left alone.
#[test]
fn a_name_too_long_in_bytes_takes_no_filepart() {
    let name = "ж".repeat(124);
    assert!(name.chars().count() + 9 <= 255 && name.len() + 9 > 255);
    let temp = tempfile::tempdir().unwrap();
    let file = local_file(&temp, &name, WHOLE);
    let root = tree::root("resume-long");
    let part = root.join(&format!("{name}.filepart"));
    tree::write(&part, &WHOLE[..5]);
    let request = resuming(copy_into(&[&file], &root), Resume::On);
    clean(&run(&request, &mut Script::default()));
    assert_eq!(tree::read(&root.join(&name)), WHOLE);
    assert_eq!(tree::read(&part), &WHOLE[..5], "not taken up");
}

#[test]
fn an_upload_takes_up_where_its_filepart_ends() {
    let temp = tempfile::tempdir().unwrap();
    let file = local_file(&temp, "a.bin", WHOLE);
    let root = tree::root("resume-up");
    tree::write(&root.join("a.bin.filepart"), &WHOLE[..5]);
    let mut request = resuming(copy_into(&[&file], &root), Resume::On);
    request.keep.verify = true;
    let mut host = Script::default();
    clean(&run(&request, &mut host));
    assert_eq!(tree::read(&root.join("a.bin")), WHOLE);
    assert!(!tree::exists(&root.join("a.bin.filepart")));
    assert_eq!(host.progress.file_done, WHOLE.len() as u64);
}

/// Review of 3715898: a copy whose check passed but whose `.filepart` could not take its name counts as
/// verified once after a Retry, and not at all when skipped.
#[test]
fn a_check_counts_only_when_its_file_ends_copied() {
    let temp = tempfile::tempdir().unwrap();
    let file = local_file(&temp, "v.bin", WHOLE);
    for (session, answer, counted) in [
        ("resume-verify-retry", Answer::Retry, 1),
        ("resume-verify-skip", Answer::Skip, 0),
    ] {
        let root = tree::root(session);
        let denied = std::io::ErrorKind::PermissionDenied;
        tree::fail_call("rename", &root.join("v.bin.filepart"), denied, 1);
        let mut request = resuming(copy_into(&[&file], &root), Resume::On);
        request.keep.verify = true;
        let mut host = Script {
            replies: VecDeque::from([Reply::once(answer)]),
            ..Script::default()
        };
        let report = run(&request, &mut host);
        assert_eq!(report.verified, counted, "{session}: {report:?}");
    }
}

#[test]
fn a_download_takes_up_where_its_filepart_ends() {
    let root = tree::root("resume-down");
    let source = tree::write(&root.join("b.bin"), WHOLE);
    let temp = tempfile::tempdir().unwrap();
    local_file(&temp, "b.bin.filepart", &WHOLE[..7]);
    let request = resuming(
        copy_into(&[&source], &VfsPath::local(temp.path())),
        Resume::On,
    );
    clean(&run(&request, &mut Script::default()));
    assert_eq!(fs::read(temp.path().join("b.bin")).unwrap(), WHOLE);
    assert!(!temp.path().join("b.bin.filepart").exists());
}

#[test]
fn a_failed_copy_keeps_its_filepart_for_the_next() {
    let temp = tempfile::tempdir().unwrap();
    let file = local_file(&temp, "c.bin", WHOLE);
    let root = tree::root("resume-kept");
    let part = root.join("c.bin.filepart");
    tree::limit_writes(&part, 6);
    let mut host = Script {
        replies: VecDeque::from([Reply::once(Answer::Skip)]),
        ..Script::default()
    };
    let request = resuming(copy_into(&[&file], &root), Resume::On);
    let report = run(&request, &mut host);
    assert_eq!(
        (report.failures.len(), report.skipped.len()),
        (1, 1),
        "{report:?}"
    );
    assert!(!tree::exists(&root.join("c.bin")));
    assert_eq!(tree::read(&part), b"", "nothing past the full disk");
    tree::write(&part, &WHOLE[..6]);
    tree::limit_writes(&part, usize::MAX);
    clean(&run(&request, &mut Script::default()));
    assert_eq!(tree::read(&root.join("c.bin")), WHOLE);
}

#[test]
fn a_filepart_as_long_as_the_source_is_started_over() {
    let temp = tempfile::tempdir().unwrap();
    let file = local_file(&temp, "d.bin", WHOLE);
    let root = tree::root("resume-over");
    tree::write(&root.join("d.bin.filepart"), &[b'x'; 40]);
    let request = resuming(copy_into(&[&file], &root), Resume::On);
    clean(&run(&request, &mut Script::default()));
    assert_eq!(tree::read(&root.join("d.bin")), WHOLE);
}

#[test]
fn text_small_files_and_resume_off_go_straight_to_their_names() {
    let temp = tempfile::tempdir().unwrap();
    let file = local_file(&temp, "e.txt", WHOLE);
    for (session, resume, text) in [
        ("resume-off", Resume::Off, TextMode::Off),
        ("resume-small", Resume::From(1000), TextMode::Off),
        ("resume-text", Resume::On, TextMode::All),
    ] {
        let root = tree::root(session);
        let mut request = resuming(copy_into(&[&file], &root), resume);
        if let Some(settings) = request.transfer_settings.as_mut() {
            settings.text = text;
        }
        clean(&run(&request, &mut Script::default()));
        let writes: Vec<String> = (tree::log(session).into_iter())
            .filter(|line| line.starts_with("open-write"))
            .collect();
        assert_eq!(writes, [format!("open-write tree://{session}/e.txt")]);
    }
}

/// The `open-write`s of a session, in order.
fn writes(session: &str) -> Vec<String> {
    (tree::log(session).into_iter())
        .filter(|line| line.starts_with("open-write"))
        .collect()
}

/// A server's file copied to a server's folder: no disk on either side, so no disk's size counted.
fn server_copy(session: &str, name: &str, resume: Resume) -> VfsPath {
    let root = tree::root(session);
    let from = tree::dir(&root.join("from"));
    let source = tree::write(&from.join(name), WHOLE);
    let into = tree::dir(&root.join("to"));
    clean(&run(
        &resuming(copy_into(&[&source], &into), resume),
        &mut Script::default(),
    ));
    assert_eq!(tree::read(&into.join(name)), WHOLE, "{session}");
    assert!(!tree::exists(&into.join(&format!("{name}.filepart"))));
    into
}

/// The threshold counts a file of just its size in (WinSCP's "files above" is "from").
#[test]
fn the_threshold_takes_a_file_of_its_own_size() {
    let size = WHOLE.len() as u64;
    for (session, threshold, through) in [
        ("resume-at", size, "g.bin.filepart"),
        ("resume-above", size + 1, "g.bin"),
        ("resume-below", size - 1, "g.bin.filepart"),
    ] {
        server_copy(session, "g.bin", Resume::From(threshold));
        let expected = format!("open-write tree://{session}/to/{through}");
        assert_eq!(writes(session), [expected], "{threshold}");
    }
}

/// A name that leaves the server's 255 bytes just room for `.filepart` takes it; one byte more, not.
#[test]
fn a_name_with_just_room_for_the_extension_takes_its_filepart() {
    for (session, length, part) in [
        ("resume-room", 255 - 9, true),
        ("resume-no-room", 255 - 8, false),
    ] {
        let name = "n".repeat(length);
        server_copy(session, &name, Resume::On);
        let written = if part {
            format!("{name}.filepart")
        } else {
            name.clone()
        };
        let expected = format!("open-write tree://{session}/to/{written}");
        assert_eq!(writes(session), [expected], "{length}");
    }
}

/// Only a file the masks send as text goes straight to its name; another goes through `.filepart`.
#[test]
fn a_file_the_text_masks_leave_out_resumes() {
    let session = "resume-masks";
    let root = tree::root(session);
    let temp = tempfile::tempdir().unwrap();
    let file = local_file(&temp, "h.bin", WHOLE);
    let mut request = resuming(copy_into(&[&file], &root), Resume::On);
    if let Some(settings) = request.transfer_settings.as_mut() {
        settings.text = TextMode::Masks("*.txt".to_string());
    }
    clean(&run(&request, &mut Script::default()));
    assert_eq!(tree::read(&root.join("h.bin")), WHOLE);
    let expected = format!("open-write tree://{session}/h.bin.filepart");
    assert_eq!(writes(session), [expected]);
}

/// A `.filepart` exactly as long as the source is no start of this copy either: started over, its old
/// bytes never taken for the copy's.
#[test]
fn a_filepart_exactly_as_long_as_the_source_is_started_over() {
    let temp = tempfile::tempdir().unwrap();
    let file = local_file(&temp, "k.bin", WHOLE);
    let root = tree::root("resume-equal");
    tree::write(&root.join("k.bin.filepart"), &[b'x'; WHOLE.len()]);
    let request = resuming(copy_into(&[&file], &root), Resume::On);
    clean(&run(&request, &mut Script::default()));
    assert_eq!(tree::read(&root.join("k.bin")), WHOLE);
    assert!(!tree::exists(&root.join("k.bin.filepart")));
}

/// A download resumed from a server that reads only from the start: what the `.filepart` holds is
/// skipped, the rest appended, whatever the `.filepart`'s own bytes are.
#[test]
fn a_download_appends_only_what_its_filepart_lacks() {
    let root = tree::root("resume-down-rest");
    let source = tree::write(&root.join("m.bin"), WHOLE);
    let temp = tempfile::tempdir().unwrap();
    local_file(&temp, "m.bin.filepart", b"ABCDEFGHI");
    let request = resuming(
        copy_into(&[&source], &VfsPath::local(temp.path())),
        Resume::On,
    );
    clean(&run(&request, &mut Script::default()));
    let mut expected = b"ABCDEFGHI".to_vec();
    expected.extend_from_slice(&WHOLE[9..]);
    assert_eq!(fs::read(temp.path().join("m.bin")).unwrap(), expected);
}

/// The progress of a resumed file counts what the `.filepart` held: the file's and the operation's
/// bytes never fall short of where the copy went on from.
#[test]
fn a_resumed_files_progress_counts_from_where_its_filepart_ended() {
    let temp = tempfile::tempdir().unwrap();
    let file = local_file(&temp, "p.bin", WHOLE);
    let root = tree::root("resume-progress");
    tree::write(&root.join("p.bin.filepart"), &WHOLE[..5]);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let noted = Rc::clone(&seen);
    let mut host = Script {
        on_progress: Some(Box::new(move |progress| {
            noted
                .borrow_mut()
                .push((progress.file_done, progress.bytes_done));
        })),
        ..Script::default()
    };
    let request = resuming(copy_into(&[&file], &root), Resume::On);
    clean(&run(&request, &mut host));
    assert_eq!(tree::read(&root.join("p.bin")), WHOLE);
    let whole = WHOLE.len() as u64;
    let seen = seen.borrow();
    assert!(
        (seen.iter())
            .all(|&(file, bytes)| [0, whole].contains(&file) && [0, whole].contains(&bytes)),
        "{seen:?}"
    );
    assert!(seen.contains(&(whole, whole)), "{seen:?}");
}

#[test]
fn a_replacement_goes_through_the_filepart() {
    let temp = tempfile::tempdir().unwrap();
    let file = local_file(&temp, "f.bin", WHOLE);
    let root = tree::root("resume-replace");
    tree::write(&root.join("f.bin"), b"old");
    let request = resuming(
        over(&[&file], &root, false, Existing::Overwrite),
        Resume::On,
    );
    clean(&run(&request, &mut Script::default()));
    assert_eq!(tree::read(&root.join("f.bin")), WHOLE);
    let log = tree::log("resume-replace");
    assert!(
        log.contains(&"open-write tree://resume-replace/f.bin.filepart".to_string()),
        "{log:?}"
    );
    assert!(!tree::exists(&root.join("f.bin.filepart")));
}
