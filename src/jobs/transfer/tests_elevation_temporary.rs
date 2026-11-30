//! "Access denied" in a copy over a file (ADR-0007): the temporary file that does not take the old
//! one's place, removed, reported or left to the helper (split from `tests_elevation`, stage review
//! R7L.14 finding 9: that file passed its size).

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::tests::{Script, request};
use super::tests_elevation::{Denied, denied_move, exact, setup};
use super::*;
use crate::jobs::elevation::Verb;
use crate::vfs::local::elevated::Request as Elevated;

fn overwriting(source: &Path, target: &Path) -> Request {
    request(&[source.to_path_buf()], target, false, Existing::Overwrite)
}

/// A copy over `a.txt` whose temporary file does not take its place (renames are denied), and from
/// the first question on nobody may delete that file. The rights come back when this is dropped,
/// before the folder is: `script` and its question hold the guards, `_temp` goes last.
struct StuckTemporary {
    guards: Rc<RefCell<Vec<Denied>>>,
    temporary: PathBuf,
    plan: Request,
    script: Script,
    _temp: tempfile::TempDir,
}

fn stuck_temporary(replies: &[Reply], elevate: bool) -> StuckTemporary {
    let (temp, source, target) = setup();
    fs::write(target.join("a.txt"), "old").unwrap();
    let temporary = target.join(".a.txt.nc-tmp");
    let plan = overwriting(&source, &target);
    let guards: Rc<RefCell<Vec<Denied>>> = Rc::default();
    let (armed, file) = (Rc::clone(&guards), temporary.clone());
    let script = Script {
        deny_moves: true,
        elevate,
        on_ask: Some(Box::new(move || {
            if armed.borrow().is_empty() {
                armed
                    .borrow_mut()
                    .extend([Denied::new(&file, "(D)"), Denied::new(&target, "(DC)")]);
            }
        })),
        ..Script::answering(replies)
    };
    StuckTemporary {
        guards,
        temporary,
        plan,
        script,
        _temp: temp,
    }
}

fn about_the_temporary(report: &Report, temporary: &Path) -> Vec<String> {
    let start = format!(
        "{}: the temporary file could not be removed: ",
        VfsPath::local(temporary)
    );
    report
        .failures
        .iter()
        .filter(|failure| failure.starts_with(&start))
        .cloned()
        .collect()
}

#[test]
fn a_temporary_file_that_cannot_be_removed_is_reported_and_the_helper_is_not_used_for_it() {
    if crate::platform::elevation::rights_bypassed() {
        return; // root passes every refusal (review E11)
    }
    let mut stuck = stuck_temporary(
        &[Reply::once(Answer::Skip), Reply::once(Answer::Skip)],
        true,
    );

    let report = run(&stuck.plan, &mut stuck.script);

    assert!(!stuck.guards.borrow().is_empty(), "the rights were taken");
    assert!(
        matches!(
            stuck.script.asked[..],
            [Question::Elevate { .. }, Question::Error { .. }]
        ),
        "{:?}",
        stuck.script.asked
    );
    assert!(
        stuck.script.elevated.is_empty(),
        "nobody agreed to the helper: {:?}",
        stuck.script.elevated
    );
    let about = about_the_temporary(&report, &stuck.temporary);
    assert_eq!(about.len(), 1, "{report:?}");
    assert!(
        about[0].contains(&format!(
            "os error {}",
            crate::platform::elevation::ACCESS_DENIED
        )),
        "{report:?}"
    );
    assert_eq!(report.failures.len(), 2, "the skip and this: {report:?}");
    assert!(stuck.temporary.exists(), "it did stay");
}

#[test]
fn once_the_helper_was_used_it_removes_the_temporary_file_with_no_question() {
    if crate::platform::elevation::rights_bypassed() {
        return; // root passes every refusal (review E11)
    }
    let mut stuck = stuck_temporary(
        &[Reply::once(Answer::Elevate), Reply::once(Answer::Skip)],
        true,
    );
    // The helper could not put it in place either: the file stays to be discarded.
    stuck.script.helper_fails = Some(|request| {
        matches!(request, Elevated::MoveFile { .. }).then(|| std::io::Error::from_raw_os_error(32))
    });

    let report = run(&stuck.plan, &mut stuck.script);

    assert_eq!(stuck.script.asked.len(), 2, "{:?}", stuck.script.asked);
    assert!(matches!(
        stuck.script.elevated[0],
        Elevated::MoveFile { .. }
    ));
    assert_eq!(
        stuck.script.elevated[1..],
        [Elevated::DeleteFile(exact(&stuck.temporary))]
    );
    assert!(about_the_temporary(&report, &stuck.temporary).is_empty());
}

#[test]
fn a_temporary_file_the_helper_could_not_remove_is_reported_too() {
    if crate::platform::elevation::rights_bypassed() {
        return; // root passes every refusal (review E11)
    }
    let mut stuck = stuck_temporary(
        &[Reply::once(Answer::Elevate), Reply::once(Answer::Skip)],
        true,
    );
    stuck.script.helper_fails = Some(|request| match request {
        Elevated::MoveFile { .. } => Some(std::io::Error::from_raw_os_error(32)),
        Elevated::DeleteFile(_) => Some(std::io::Error::from_raw_os_error(
            crate::platform::elevation::ACCESS_DENIED,
        )),
        _ => None,
    });

    let report = run(&stuck.plan, &mut stuck.script);

    assert_eq!(stuck.script.elevated.len(), 2);
    assert_eq!(
        about_the_temporary(&report, &stuck.temporary).len(),
        1,
        "{report:?}"
    );
}

#[test]
fn a_temporary_file_that_is_gone_already_is_not_reported() {
    let (_temp, source, target) = setup();
    fs::write(target.join("a.txt"), "old").unwrap();
    let plan = overwriting(&source, &target);
    let temporary = target.join(".a.txt.nc-tmp");
    let file = temporary.clone();
    let mut script = Script {
        deny_moves: true,
        on_ask: Some(Box::new(move || fs::remove_file(&file).unwrap())),
        ..Script::answering(&[Reply::once(Answer::Skip)])
    };

    let report = run(&plan, &mut script);

    assert_eq!(report.failures.len(), 1, "only the skip: {report:?}");
    assert!(about_the_temporary(&report, &temporary).is_empty());
    assert!(script.elevated.is_empty());
}

#[test]
fn a_temporary_link_that_did_not_take_its_place_goes_as_a_link() {
    let temp = tempfile::tempdir().unwrap();
    let real = temp.path().join("real");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("inside.txt"), "x").unwrap();
    let link = temp.path().join("link");
    crate::platform::files::make_link(crate::platform::files::NewLink::Junction, &real, &link)
        .unwrap();
    let target = temp.path().join("to");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("link"), "old").unwrap();
    let plan = overwriting(&link, &target);
    let mut script = Script {
        deny_moves: true,
        ..Script::answering(&[Reply::once(Answer::Skip)])
    };

    let report = run(&plan, &mut script);

    let temporary = target.join(".link.nc-tmp");
    assert!(
        fs::symlink_metadata(&temporary).is_err(),
        "the temporary link is gone: {report:?}"
    );
    assert_eq!(report.failures.len(), 1, "only the skip: {report:?}");
    assert_eq!(
        fs::read(real.join("inside.txt")).unwrap(),
        b"x",
        "the link's target stays"
    );
    assert_eq!(fs::read(target.join("link")).unwrap(), b"old");
}

#[test]
fn replacing_through_a_temporary_file_names_the_target() {
    let (_temp, source, target) = setup();
    let old = target.join("a.txt");
    fs::write(&old, "old").unwrap();
    let plan = request(
        std::slice::from_ref(&source),
        &target,
        false,
        Existing::Overwrite,
    );
    let mut script = denied_move(&[Reply::once(Answer::Elevate)]);

    run(&plan, &mut script);

    assert_eq!(
        script.asked[0],
        Question::Elevate {
            path: VfsPath::local(&old),
            verb: Verb::Replace
        }
    );
}
