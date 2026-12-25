//! F5 / F6 / Shift+F6 with a mask typed as the target (FAR's `ConvertWildcards`), from the keys to the
//! disk: the owner's friend's `*.clear` (2026-12-25) and several items by one mask.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::dialog::{Dialog, FormAction};
use super::fileops::tests::app_in;
use super::form::Form;
use super::transfer_dialog::{COPY_BUTTON, MULTIPLE_TARGETS, TARGET};
use super::{App, Overlay};

pub(super) fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers));
    app.tick();
}

pub(super) fn form(app: &mut App) -> &mut Form {
    match &mut app.overlay {
        Some(Overlay::Dialog(Dialog::Form {
            form,
            action: FormAction::Transfer { .. },
        })) => form,
        _ => panic!("no copy dialog"),
    }
}

/// The panel on `dir`, read.
pub(super) fn app_on(dir: &std::path::Path, count: usize) -> App {
    let mut app = app_in(dir);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.panels[0].entries.len() != count || app.panels[0].reading().is_some() {
        assert!(
            std::time::Instant::now() < deadline,
            "the panel was not read"
        );
        app.tick();
    }
    app
}

/// The dialog open: `typed` as the target ("Process multiple destinations" ticked for a `;` in it), then
/// its first button (Copy, Rename or Move).
pub(super) fn type_and_go(app: &mut App, key: KeyCode, modifiers: KeyModifiers, typed: &str) {
    press(app, key, modifiers);
    form(app).set_edit_text(TARGET, typed);
    if typed.contains(';') {
        form(app).set_checked(MULTIPLE_TARGETS, true);
    }
    form(app).focus_item(COPY_BUTTON);
    press(app, KeyCode::Enter, KeyModifiers::NONE);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.tasks.active() > 0 || app.shown_task.is_some() || app.is_waiting() {
        assert!(
            std::time::Instant::now() < deadline,
            "the operation did not end"
        );
        app.tick();
    }
}

/// What is shown over the panels: a message's lines, or that something else is.
pub(super) fn shown(app: &App) -> Option<Vec<String>> {
    match &app.overlay {
        None => None,
        Some(Overlay::Dialog(Dialog::Message { lines, .. })) => Some(lines.clone()),
        Some(_) => Some(vec!["another window".to_string()]),
    }
}

pub(super) fn names(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The friend's F6 on `R:\Crossway` with `*.clear`: "os error 123" before. Shift+F6 too.
#[test]
fn f6_and_shift_f6_with_a_mask_rename_the_folder_and_the_cursor_follows() {
    for (key, modifiers) in [
        (KeyCode::F(6), KeyModifiers::NONE),
        (KeyCode::F(6), KeyModifiers::SHIFT),
    ] {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir(temp.path().join("Crossway")).unwrap();
        std::fs::write(temp.path().join("Crossway").join("f.txt"), "f").unwrap();
        let mut app = app_on(temp.path(), 2);
        app.panels[0].go_to_name("Crossway");
        type_and_go(&mut app, key, modifiers, "*.clear");
        assert_eq!(shown(&app), None, "{modifiers:?}");
        assert_eq!(names(temp.path()), ["Crossway.clear"], "{modifiers:?}");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while app.panels[0].current().map(|entry| entry.name.as_str()) != Some("Crossway.clear") {
            assert!(
                std::time::Instant::now() < deadline,
                "the cursor is not on the new name"
            );
            app.tick();
        }
    }
}

/// F5 of several selected files with `*.bak`: each its own copy beside itself; no "not an existing
/// directory" for the mask.
#[test]
fn f5_of_selected_files_with_a_mask_copies_each_beside_itself() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("a.txt"), "a").unwrap();
    std::fs::write(temp.path().join("b.rs"), "b").unwrap();
    let mut app = app_on(temp.path(), 3);
    super::fileops::tests::select_all_files(&mut app);
    type_and_go(&mut app, KeyCode::F(5), KeyModifiers::NONE, "*.bak");
    assert_eq!(shown(&app), None, "no error");
    assert_eq!(names(temp.path()), ["a.bak", "a.txt", "b.bak", "b.rs"]);
}

/// A folder typed before the mask (the passive panel's, say) takes the new names; two targets split
/// by `;` each make theirs.
#[test]
fn a_mask_after_a_folder_and_two_masked_targets_each_make_their_names() {
    let temp = tempfile::tempdir().unwrap();
    let (from, to) = (temp.path().join("from"), temp.path().join("to"));
    std::fs::create_dir_all(&from).unwrap();
    std::fs::create_dir(&to).unwrap();
    std::fs::write(from.join("report.txt"), "r").unwrap();
    let mut app = app_on(&from, 2);
    app.panels[0].go_to_name("report.txt");
    let typed = format!("{};*.old", to.join("*.bak").display());
    type_and_go(&mut app, KeyCode::F(5), KeyModifiers::NONE, &typed);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while names(&from).len() < 2 {
        assert!(
            std::time::Instant::now() < deadline,
            "the second target was not made"
        );
        app.tick();
    }
    assert_eq!(names(&to), ["report.bak"]);
    assert_eq!(names(&from), ["report.old", "report.txt"]);
}
