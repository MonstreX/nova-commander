//! "Access denied" in a copy or move (ADR-0007): the user's answers and what reaches the helper. The
//! helper itself is `vfs::local::elevated`'s; here it is a script.

use std::fs;
use std::path::Path;
#[cfg(windows)]
use std::process::Command;

use super::tests::{Script, request};
use super::*;
use crate::jobs::elevation::Verb;
use crate::vfs::local::elevated::Request as Elevated;
use crate::vfs::local::elevated_session::{self, Policy, not_started};

pub(super) fn denied_move(replies: &[Reply]) -> Script {
    Script {
        deny_moves: true,
        elevate: true,
        ..Script::answering(replies)
    }
}

pub(super) fn setup() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("a.txt");
    fs::write(&source, "a").unwrap();
    let target = temp.path().join("to");
    fs::create_dir(&target).unwrap();
    (temp, source, target)
}

#[test]
fn a_denied_move_asks_and_goes_through_the_helper() {
    let (_temp, source, target) = setup();
    let plan = request(std::slice::from_ref(&source), &target, true, Existing::Ask);
    let mut script = denied_move(&[Reply::once(Answer::Elevate)]);

    let report = run(&plan, &mut script);

    assert!(report.failures.is_empty(), "{report:?}");
    assert!(matches!(
        script.asked[..],
        [Question::Elevate {
            verb: Verb::Move,
            ..
        }]
    ));
    assert!(matches!(script.elevated[..], [Elevated::MoveFile { .. }]));
    assert_eq!(fs::read(target.join("a.txt")).unwrap(), b"a");
    assert!(!source.exists());
}

#[test]
fn skip_goes_on_to_the_usual_error_question() {
    let (_temp, source, target) = setup();
    let plan = request(std::slice::from_ref(&source), &target, true, Existing::Ask);
    let mut script = denied_move(&[Reply::once(Answer::Skip), Reply::once(Answer::Skip)]);

    let report = run(&plan, &mut script);

    assert_eq!(script.asked.len(), 2, "{:?}", script.asked);
    assert!(matches!(script.asked[0], Question::Elevate { .. }));
    assert!(matches!(script.asked[1], Question::Error { .. }));
    assert!(script.elevated.is_empty());
    assert_eq!(report.failures.len(), 1);
    assert!(source.exists(), "nothing was moved");
}

#[test]
fn esc_stops_the_operation_with_no_other_question() {
    let (_temp, source, target) = setup();
    let plan = request(std::slice::from_ref(&source), &target, true, Existing::Ask);
    let mut script = denied_move(&[Reply::once(Answer::Cancel)]);

    let report = run(&plan, &mut script);

    assert!(report.cancelled);
    assert_eq!(script.asked.len(), 1, "{:?}", script.asked);
    assert!(script.elevated.is_empty());
    assert!(source.exists());
}

#[test]
fn for_all_asks_once() {
    let (temp, source, target) = setup();
    let second = temp.path().join("b.txt");
    fs::write(&second, "b").unwrap();
    let plan = request(&[source, second], &target, true, Existing::Ask);
    let mut script = denied_move(&[Reply::always(Answer::Elevate)]);

    let report = run(&plan, &mut script);

    assert!(report.failures.is_empty(), "{report:?}");
    assert_eq!(script.asked.len(), 1, "{:?}", script.asked);
    assert_eq!(script.elevated.len(), 2);
}

#[test]
fn without_a_helper_to_offer_the_failure_is_the_usual_one() {
    let (_temp, source, target) = setup();
    let plan = request(std::slice::from_ref(&source), &target, true, Existing::Ask);
    let mut script = Script {
        deny_moves: true,
        ..Script::answering(&[Reply::once(Answer::Skip)])
    };

    let report = run(&plan, &mut script);

    assert!(matches!(script.asked[..], [Question::Error { .. }]));
    assert_eq!(report.failures.len(), 1);
}

/// Denies Everyone `rights` on `path` until dropped; only on the test's own temporary files. On Unix
/// a folder's `(WD)`, `(AD)` and `(DC)` are its write bit taken off; a file's `(D)` is its folder's.
pub(super) struct Denied(std::path::PathBuf);

#[cfg(windows)]
impl Denied {
    pub(super) fn new(path: &Path, rights: &str) -> Self {
        icacls(path, &["/deny", &format!("*S-1-1-0:{rights}")]);
        Self(path.to_path_buf())
    }
}

#[cfg(windows)]
impl Drop for Denied {
    fn drop(&mut self) {
        icacls(&self.0, &["/reset", "/T"]);
    }
}

#[cfg(unix)]
impl Denied {
    pub(super) fn new(path: &Path, _rights: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;
        if path.is_dir() {
            fs::set_permissions(path, fs::Permissions::from_mode(0o555)).unwrap();
        }
        Self(path.to_path_buf())
    }
}

#[cfg(unix)]
impl Drop for Denied {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        if self.0.is_dir() {
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
        }
    }
}

#[cfg(windows)]
fn icacls(path: &Path, arguments: &[&str]) {
    let done = Command::new("icacls")
        .arg(path)
        .args(arguments)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
}

fn helping(replies: &[Reply]) -> Script {
    Script {
        elevate: true,
        ..Script::answering(replies)
    }
}

pub(super) fn exact(path: &Path) -> std::path::PathBuf {
    crate::platform::files::exact_path(path)
}

#[test]
fn a_denied_copy_asks_about_the_source_and_goes_through_the_helper() {
    if crate::platform::elevation::rights_bypassed() {
        return; // root passes every refusal (review E11)
    }
    let (_temp, source, target) = setup();
    let _denied = Denied::new(&target, "(WD)");
    let plan = request(std::slice::from_ref(&source), &target, false, Existing::Ask);
    let mut script = helping(&[Reply::once(Answer::Elevate)]);

    run(&plan, &mut script);

    assert_eq!(
        script.asked[0],
        Question::Elevate {
            path: VfsPath::local(&source),
            verb: Verb::Copy
        },
        "FAR names what is copied"
    );
    assert_eq!(
        script.elevated,
        [Elevated::CopyFile {
            from: exact(&source),
            to: exact(&target.join("a.txt")),
            decrypt: false,
        }]
    );
}

/// The review of U18: FAR's Decrypt answer goes to the helper too, the copy it makes decrypted.
#[test]
fn a_denied_copy_to_be_decrypted_reaches_the_helper_decrypting() {
    if crate::platform::elevation::rights_bypassed() {
        return; // root passes every refusal (review E11)
    }
    let (_temp, source, target) = setup();
    let _denied = Denied::new(&target, "(WD)");
    let plan = request(std::slice::from_ref(&source), &target, false, Existing::Ask);
    let mut script = Script {
        loses_encryption: true,
        ..helping(&[Reply::once(Answer::Overwrite), Reply::once(Answer::Elevate)])
    };

    run(&plan, &mut script);

    assert!(
        matches!(script.asked[0], Question::Decrypt { .. }),
        "{:?}",
        script.asked
    );
    assert_eq!(
        script.elevated,
        [Elevated::CopyFile {
            from: exact(&source),
            to: exact(&target.join("a.txt")),
            decrypt: true,
        }]
    );
}

#[test]
fn esc_at_a_denied_copy_stops_and_skip_leaves_the_usual_question() {
    if crate::platform::elevation::rights_bypassed() {
        return; // root passes every refusal (review E11)
    }
    let (_temp, source, target) = setup();
    let _denied = Denied::new(&target, "(WD)");
    let plan = request(std::slice::from_ref(&source), &target, false, Existing::Ask);

    let mut stopped = helping(&[Reply::once(Answer::Cancel)]);
    assert!(run(&plan, &mut stopped).cancelled);
    assert_eq!(stopped.asked.len(), 1);

    let mut skipped = helping(&[Reply::once(Answer::Skip), Reply::once(Answer::Skip)]);
    let report = run(&plan, &mut skipped);
    assert!(matches!(skipped.asked[1], Question::Error { .. }));
    assert!(skipped.elevated.is_empty());
    assert_eq!(report.failures.len(), 1);
}

#[test]
fn a_copy_cancelled_inside_the_helper_cancels_the_operation() {
    if crate::platform::elevation::rights_bypassed() {
        return; // root passes every refusal (review E11)
    }
    let (_temp, source, target) = setup();
    let _denied = Denied::new(&target, "(WD)");
    let plan = request(std::slice::from_ref(&source), &target, false, Existing::Ask);
    let mut script = helping(&[Reply::once(Answer::Elevate)]);
    script.helper_fails = Some(|_| Some(std::io::ErrorKind::Interrupted.into()));

    assert!(run(&plan, &mut script).cancelled);
    assert_eq!(script.asked.len(), 1, "no error question after a cancel");
}

#[test]
fn a_helper_that_could_not_start_leaves_the_error_and_is_not_offered_again() {
    let (temp, source, target) = setup();
    let second = temp.path().join("b.txt");
    fs::write(&second, "b").unwrap();
    let plan = request(&[source, second], &target, true, Existing::Ask);
    let mut script = denied_move(&[
        Reply::always(Answer::Elevate),
        Reply::once(Answer::Skip),
        Reply::once(Answer::Skip),
    ]);
    script.helper_fails = Some(|_| Some(not_started(std::io::Error::from_raw_os_error(1223))));

    let report = run(&plan, &mut script);

    assert_eq!(script.elevated.len(), 1, "one prompt, not one per file");
    assert!(matches!(script.asked[0], Question::Elevate { .. }));
    let Question::Error { message, .. } = &script.asked[1] else {
        panic!("{:?}", script.asked[1]);
    };
    assert!(
        message.contains(&format!(
            "os error {}",
            crate::platform::elevation::ACCESS_DENIED
        )),
        "the object's own error: {message}"
    );
    assert!(matches!(script.asked[2], Question::Error { .. }));
    assert_eq!(report.failures.len(), 2);
}

#[test]
fn retry_after_a_skipped_question_asks_again() {
    let (_temp, source, target) = setup();
    let plan = request(std::slice::from_ref(&source), &target, true, Existing::Ask);
    let mut script = denied_move(&[
        Reply::once(Answer::Skip),
        Reply::once(Answer::Retry),
        Reply::once(Answer::Elevate),
    ]);

    let report = run(&plan, &mut script);

    assert!(report.failures.is_empty(), "{report:?}");
    assert!(matches!(script.asked[2], Question::Elevate { .. }));
    assert_eq!(script.elevated.len(), 1);
}

#[test]
fn the_sessions_yes_asks_nothing_and_its_no_only_the_usual_question() {
    let (_temp, source, target) = setup();
    let plan = request(std::slice::from_ref(&source), &target, true, Existing::Ask);

    elevated_session::set_policy(Policy::Never);
    let mut refused = denied_move(&[Reply::once(Answer::Skip)]);
    run(&plan, &mut refused);
    elevated_session::set_policy(Policy::Ask);
    assert!(matches!(refused.asked[..], [Question::Error { .. }]));
    assert!(refused.elevated.is_empty());

    elevated_session::set_policy(Policy::Always);
    let mut allowed = denied_move(&[]);
    let report = run(&plan, &mut allowed);
    elevated_session::set_policy(Policy::Ask);
    assert!(report.failures.is_empty(), "{report:?}");
    assert!(allowed.asked.is_empty());
    assert_eq!(allowed.elevated.len(), 1);
}

#[test]
fn the_moved_sources_removal_goes_through_the_helper() {
    if crate::platform::elevation::rights_bypassed() {
        return; // root passes every refusal (review E11)
    }
    let temp = tempfile::tempdir().unwrap();
    let protected = temp.path().join("protected");
    fs::create_dir(&protected).unwrap();
    let source = protected.join("a.txt");
    fs::write(&source, "a").unwrap();
    let target = temp.path().join("to");
    fs::create_dir(&target).unwrap();
    let _denied = (Denied::new(&source, "(D)"), Denied::new(&protected, "(DC)"));
    let plan = request(std::slice::from_ref(&source), &target, true, Existing::Ask);
    // A file nobody may delete cannot be opened for the copy either: the first answer is for all.
    let mut script = helping(&[Reply::always(Answer::Elevate)]);
    script.cross_volume = true;

    let report = run(&plan, &mut script);

    assert!(report.failures.is_empty(), "{report:?}");
    assert_eq!(script.asked.len(), 1, "{:?}", script.asked);
    assert_eq!(
        script.elevated.last(),
        Some(&Elevated::DeleteFile(exact(&source)))
    );
}

#[test]
fn a_denied_folder_is_made_through_the_helper() {
    if crate::platform::elevation::rights_bypassed() {
        return; // root passes every refusal (review E11)
    }
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("empty");
    fs::create_dir(&source).unwrap();
    let target = temp.path().join("to");
    fs::create_dir(&target).unwrap();
    let _denied = Denied::new(&target, "(AD)");
    let plan = request(std::slice::from_ref(&source), &target, false, Existing::Ask);
    let mut script = helping(&[Reply::once(Answer::Elevate)]);

    run(&plan, &mut script);

    assert!(matches!(
        script.asked[0],
        Question::Elevate {
            verb: Verb::Create,
            ..
        }
    ));
    assert_eq!(
        script.elevated,
        [Elevated::CreateDirectory(exact(&target.join("empty")))]
    );
}

/// The read-only attribute of a protected target comes off through the helper and goes back after a
/// failure the same way; the temporary file is removed by it with no question. Windows' own: a Unix
/// file's mode is its owner's to change, whatever the folder.
#[cfg(windows)]
#[test]
fn a_protected_read_only_target_and_the_temporary_file_are_left_as_they_were() {
    let (_temp, source, target) = setup();
    let old = target.join("a.txt");
    fs::write(&old, "old").unwrap();
    crate::platform::files::set_read_only(&old, true).unwrap();
    let _denied = Denied::new(&old, "(WA)");
    let plan = request(
        std::slice::from_ref(&source),
        &target,
        false,
        Existing::Overwrite,
    );
    let mut script = helping(&[
        Reply::once(Answer::Overwrite),
        Reply::always(Answer::Elevate),
        Reply::once(Answer::Cancel),
    ]);
    script.helper_fails = Some(|request| {
        matches!(request, Elevated::MoveFile { .. }).then(|| std::io::Error::from_raw_os_error(32))
    });

    let report = run(&plan, &mut script);

    assert!(report.cancelled);
    assert!(matches!(script.asked[0], Question::ReadOnly { .. }));
    assert!(matches!(
        script.asked[1],
        Question::Elevate {
            verb: Verb::SetAttributes,
            ..
        }
    ));
    let exact_old = exact(&old);
    assert_eq!(
        script.elevated[0],
        Elevated::SetReadOnly {
            path: exact_old.clone(),
            read_only: false
        }
    );
    assert!(matches!(script.elevated[1], Elevated::MoveFile { .. }));
    assert_eq!(
        script.elevated[2],
        Elevated::SetReadOnly {
            path: exact_old,
            read_only: true
        },
        "its read-only comes back"
    );
    assert_eq!(fs::read(&old).unwrap(), b"old");
    assert!(
        !target.join(".a.txt.nc-tmp").exists(),
        "the temporary file is gone"
    );
}
