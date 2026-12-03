//! The verification's result in a panel's status line (owner 2026-12-03): on the target panel, until a
//! key, which still does what it does; a report with something else to tell carries it as a line.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::dialog::Dialog;
use crate::app::fileops::tests::app_in;
use crate::app::{Overlay, Side};
use crate::vfs::VfsPath;

fn verified(count: u64) -> Report {
    Report {
        verified: count,
        ..Report::default()
    }
}

#[test]
fn the_line_counts_the_files_and_none_is_nothing() {
    assert_eq!(verified_line(&verified(0)), None);
    assert_eq!(
        verified_line(&verified(1)).as_deref(),
        Some("Verified: 1 file, all the same as their sources")
    );
    assert_eq!(
        verified_line(&verified(3)).as_deref(),
        Some("Verified: 3 files, all the same as their sources")
    );
}

#[test]
fn a_clean_copy_tells_it_on_the_target_panel_until_a_key() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("into");
    std::fs::create_dir(&target).unwrap();
    for name in ["a", "b"] {
        std::fs::write(temp.path().join(name), name).unwrap();
    }
    let mut app = app_in(temp.path());
    app.active = Side::Left;
    app.panels[1]
        .change_dir(&VfsPath::local(&target), None)
        .unwrap();
    app.finish_operation(("Copy", &target), &verified(2), None);
    assert!(app.overlay.is_none(), "no window to close");
    assert_eq!(app.panels[0].notice, None);
    let shown = app.panels[1].notice.clone().unwrap_or_default();
    assert!(shown.starts_with("Verified: 2 files"), "{shown}");
    let before = app.panels[0].cursor;
    app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    assert_eq!(app.panels[1].notice, None, "gone at the key");
    assert_eq!(
        app.panels[0].cursor,
        before + 1,
        "the key still moved the cursor"
    );
}

/// The target shown on the active panel (a copy within its own folder's sub-folder typed): there.
#[test]
fn the_notice_goes_to_the_panel_showing_the_target() {
    let temp = tempfile::tempdir().unwrap();
    let other = temp.path().join("other");
    std::fs::create_dir(&other).unwrap();
    let mut app = app_in(temp.path());
    app.active = Side::Left;
    app.panels[1]
        .change_dir(&VfsPath::local(&other), None)
        .unwrap();
    app.show_notice(temp.path(), "seen".to_string());
    assert_eq!(app.panels[0].notice.as_deref(), Some("seen"));
    assert!(app.dismiss_notice());
    assert!(!app.dismiss_notice(), "none left");
    // A folder neither panel shows, nor its parent.
    let away = tempfile::tempdir().unwrap();
    let elsewhere = away.path().join("deep").join("nowhere");
    app.show_notice(&elsewhere, "passive".to_string());
    assert_eq!(
        app.panels[1].notice.as_deref(),
        Some("passive"),
        "else the passive one"
    );
}

/// Review of 3715898: a copy to a new name (`b.txt` typed) tells it where that name's folder is shown.
#[test]
fn a_new_names_notice_goes_to_its_folders_panel() {
    let temp = tempfile::tempdir().unwrap();
    let other = temp.path().join("other");
    std::fs::create_dir(&other).unwrap();
    let mut app = app_in(temp.path());
    app.active = Side::Left;
    app.panels[1]
        .change_dir(&VfsPath::local(&other), None)
        .unwrap();
    app.show_notice(&temp.path().join("b.txt"), "renamed".to_string());
    assert_eq!(app.panels[0].notice.as_deref(), Some("renamed"));
    assert_eq!(app.panels[1].notice, None);
}

/// Review of 3715898: a side showing the quick view (or the tree, the info) draws no status line - the
/// notice goes to the side showing files.
#[test]
fn a_notice_never_goes_where_no_files_are_shown() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.active = Side::Left;
    app.show_quick_view_on(Side::Right);
    assert!(!app.shows_files(Side::Right));
    app.show_notice(temp.path(), "seen".to_string());
    assert_eq!(app.panels[0].notice.as_deref(), Some("seen"));
    assert_eq!(app.panels[1].notice, None);
}

/// Review of 3715898: nothing told of a cancelled copy (it would read as a whole copy checked).
#[test]
fn a_cancelled_copy_tells_nothing_verified() {
    let report = Report {
        cancelled: true,
        ..verified(2)
    };
    assert_eq!(verified_line(&report), None);
}

/// Review of 3715898: a mouse press or the wheel takes the notice away as a key does; a move does not.
#[test]
fn a_mouse_press_takes_the_notice_away() {
    use crate::app::console_input::{Mouse, MouseAction};
    use crate::platform::input::MouseButtons;
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let event = |action, left| {
        let buttons = MouseButtons {
            left,
            right: false,
            middle: false,
        };
        Mouse {
            column: 5,
            row: 5,
            buttons,
            pressed: buttons,
            action,
            modifiers: KeyModifiers::NONE,
        }
    };
    app.panels[1].notice = Some("seen".to_string());
    app.handle_mouse(event(MouseAction::Moved, false));
    assert!(app.panels[1].notice.is_some(), "a move leaves it");
    assert!(app.handle_mouse(event(MouseAction::Wheel(1), false)));
    assert_eq!(app.panels[1].notice, None, "the wheel takes it");
    app.panels[1].notice = Some("seen".to_string());
    app.handle_mouse(event(MouseAction::Button, true));
    assert_eq!(app.panels[1].notice, None, "a press takes it");
}

#[test]
fn a_report_with_more_to_tell_carries_the_line() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let report = Report {
        not_kept: vec!["a.txt: times not kept".to_string()],
        ..verified(4)
    };
    app.finish_operation(("Copy", temp.path()), &report, None);
    let Some(Overlay::Dialog(Dialog::Message { lines, .. })) = &app.overlay else {
        panic!("a message: {:?}", app.overlay.is_some());
    };
    assert_eq!(
        lines.last().map(String::as_str),
        Some("Verified: 4 files, all the same as their sources")
    );
    assert!(app.panels.iter().all(|panel| panel.notice.is_none()));
}
