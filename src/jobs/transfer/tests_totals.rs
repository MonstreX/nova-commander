//! The totals counted beside the operation (`job.rs`) must not stand in its way.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::tests::request;
use super::*;

/// Runs `request` to its end; the message of each error asked about, skipped.
fn errors_of(request: Request) -> (Vec<String>, Progress) {
    let mut job = Job::start(request, None);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut errors = Vec::new();
    while job.finished().is_none() {
        assert!(Instant::now() < deadline, "the job did not end");
        let asked = job.question().cloned();
        if let Some(question) = asked {
            errors.push(format!("{question:?}"));
            job.answer(Reply::once(Answer::Skip));
        }
        std::thread::yield_now();
    }
    (errors, job.progress())
}

/// `root/project` with `folders` folders in it, each with one inside.
fn project(root: &Path, folders: usize) -> PathBuf {
    let project = root.join("project");
    for number in 0..folders {
        fs::create_dir_all(project.join(format!("unit{number}")).join("deep")).unwrap();
    }
    project
}

/// A move that copies (here off the disk to a provider's panel) keeps its totals.
#[test]
fn a_move_elsewhere_is_counted() {
    let temp = tempfile::tempdir().unwrap();
    let project = project(temp.path(), 3);
    let target = crate::vfs::test_tree::root("totals-move");
    let mut request = request(&[project], temp.path(), true, Existing::Ask);
    request.target = target;
    let mut job = Job::start(request, None);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !(job.finished().is_some() && job.progress().totals_known) {
        assert!(Instant::now() < deadline, "no totals");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The owner's friend 2026-12-22: a folder moved into one just made on the same disk was refused with
/// "Access denied", and moved on Retry. Windows renames no folder while one inside it is open, and the
/// count beside the move was reading them.
#[test]
fn a_folder_moved_on_its_disk_is_not_held_by_the_count() {
    let temp = tempfile::tempdir().unwrap();
    let mut project = project(temp.path(), 100);
    for round in 0..30 {
        let made = temp.path().join(format!("made{round}"));
        fs::create_dir(&made).unwrap();
        let (errors, progress) = errors_of(request(&[project.clone()], &made, true, Existing::Ask));
        assert_eq!(errors, Vec::<String>::new(), "round {round}");
        assert!(!progress.totals_known, "nothing is counted: FAR's rule");
        project = made.join("project");
        assert!(project.join("unit99").join("deep").is_dir());
    }
}
