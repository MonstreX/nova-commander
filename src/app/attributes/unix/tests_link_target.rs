//! far2l's question before a link gets a target that does not exist (`setattr.cpp`'s
//! `SetAttrSymlinkWarn`): Skip and Esc leave the link as it was, Change sets it; a target that exists
//! (by the link's folder) is set without a question; "Show Uid / Gid" kept for the next dialog
//! (`Opt.OwnerGroupShowId`). Real links in a temporary folder.

#![cfg(unix)]

use std::os::unix::fs::symlink;
use std::path::Path;

use crate::app::dialog::{ConfirmAction, Dialog, DialogOutcome};
use crate::app::fileops::tests::{app_in, finish_transfer, submit_dialog};
use crate::app::{App, Overlay};
use crate::jobs::attributes::times::TimeFormat;
use crate::jobs::attributes::{Request, TimeEdit, UnixRequest};

/// A request that changes only `link`'s target.
fn retarget(link: &Path, target: &str) -> Request {
    Request {
        items: vec![link.to_path_buf()],
        wanted: [None; 20],
        owner: String::new(),
        times: std::array::from_fn(|_| TimeEdit::default()),
        utc: false,
        format: TimeFormat::current(),
        subfolders: false,
        link_target: Some(target.to_string()),
        unix: Some(UnixRequest::default()),
    }
}

/// `dir` with `a.txt` and the link `l` to it; the program in `dir`.
fn a_link(dir: &Path) -> (std::path::PathBuf, App) {
    std::fs::write(dir.join("a.txt"), "a").unwrap();
    std::fs::write(dir.join("b.txt"), "b").unwrap();
    let link = dir.join("l");
    symlink("a.txt", &link).unwrap();
    (link, app_in(dir))
}

fn set(app: &mut App, link: &Path, target: &str) {
    app.set_unix_attributes(retarget(link, target), Some("a.txt".to_string()), None);
    crate::app::waiting::finish_waiting(app);
}

fn target_of(link: &Path) -> String {
    std::fs::read_link(link).unwrap().display().to_string()
}

#[test]
fn a_target_that_does_not_exist_is_asked_about_and_skip_leaves_the_link() {
    let temp = tempfile::tempdir().unwrap();
    let (link, mut app) = a_link(temp.path());
    set(&mut app, &link, "gone.txt");
    let Some(Overlay::Dialog(Dialog::Confirm {
        title,
        lines,
        buttons,
        action: ConfirmAction::LinkTargetMissing(..),
        ..
    })) = &app.overlay
    else {
        panic!("no question: {:?}", app.overlay.is_some());
    };
    assert_eq!(title, "Error");
    assert_eq!(lines[0], format!("For symlink '{}'", link.display()));
    assert_eq!(lines[1], "new target 'gone.txt' does not exist");
    assert_eq!(lines[2], "(current target 'a.txt')");
    assert_eq!(lines[4], "Skip or change symlink target anyway?");
    assert_eq!(buttons, &["Skip", "Change"]);
    submit_dialog(&mut app, DialogOutcome::Button(0));
    finish_transfer(&mut app);
    assert_eq!(target_of(&link), "a.txt");
}

#[test]
fn change_sets_a_target_that_does_not_exist_and_esc_does_not() {
    let temp = tempfile::tempdir().unwrap();
    let (link, mut app) = a_link(temp.path());
    set(&mut app, &link, "gone.txt");
    submit_dialog(&mut app, DialogOutcome::Cancel);
    finish_transfer(&mut app);
    assert_eq!(target_of(&link), "a.txt", "Esc is Skip");
    set(&mut app, &link, "gone.txt");
    submit_dialog(&mut app, DialogOutcome::Button(1));
    finish_transfer(&mut app);
    assert_eq!(target_of(&link), "gone.txt");
}

/// far2l's `Opt.OwnerGroupShowId`: "Show Uid / Gid" as the last dialog left it, whatever its button.
#[test]
fn show_uid_gid_is_kept_for_the_next_dialog() {
    use crate::app::dialog::FormAction;
    let temp = tempfile::tempdir().unwrap();
    let (link, mut app) = a_link(temp.path());
    let open = |app: &mut App| {
        let targets = super::super::read_targets(vec![link.clone()]).unwrap();
        let session = super::UnixSession::new(targets, "l".into(), None, TimeFormat::current());
        app.attributes_read(Ok(super::super::Opened::Unix(session)), None);
    };
    fn shown(app: &mut App) -> (bool, &mut super::UnixSession) {
        match &mut app.overlay {
            Some(Overlay::Dialog(Dialog::Form {
                form,
                action: FormAction::UnixAttributes(session),
            })) => (form.is_checked(super::layout::SHOW_ID), session),
            _ => panic!("no dialog"),
        }
    }
    open(&mut app);
    let (checked, session) = shown(&mut app);
    assert!(!checked && !session.show_id, "off at first, as far2l's");
    session.show_id = true;
    submit_dialog(&mut app, DialogOutcome::Cancel);
    assert!(app.prefs.owner_group_show_id);
    open(&mut app);
    let (checked, session) = shown(&mut app);
    assert!(checked && session.show_id, "kept");
}

#[test]
fn a_target_that_exists_by_the_links_folder_is_set_without_a_question() {
    let temp = tempfile::tempdir().unwrap();
    let (link, mut app) = a_link(temp.path());
    set(&mut app, &link, "b.txt");
    assert!(
        !matches!(app.overlay, Some(Overlay::Dialog(Dialog::Confirm { .. }))),
        "no question"
    );
    finish_transfer(&mut app);
    assert_eq!(target_of(&link), "b.txt");
}
