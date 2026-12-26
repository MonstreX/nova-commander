//! The panels after a deletion, as FAR leaves them (U18a): the cursor keeps its name or, the name gone,
//! goes to the first unselected item after a selected one, else stays at its place
//! (`FileList::ReadFileNames`); the other panel inside what was deleted goes to this panel's folder
//! (`CheckUpdateAnotherPanel`, `ShellUpdatePanels`).

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use super::super::dialog::{Dialog, DialogOutcome};
use super::super::fileops::tests::{app_in, finish_transfer, submit_dialog};
use super::super::form::Control;
use super::super::{App, Overlay};
use crate::vfs::VfsPath;

fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers));
    app.handle_key(KeyEvent::new_with_kind(
        code,
        modifiers,
        KeyEventKind::Release,
    ));
}

/// Shift+Del answered "Delete" in every question it brings (FAR's first button), to the end.
fn delete_all(app: &mut App) {
    press(app, KeyCode::Delete, KeyModifiers::SHIFT);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if let Some(Overlay::Dialog(Dialog::Form { form, .. })) = &app.overlay {
            let first = (form.items.iter())
                .position(|item| matches!(item.control, Control::Button { .. }))
                .expect("a button");
            submit_dialog(app, DialogOutcome::Button(first));
            continue;
        }
        if app.tasks.active() == 0 && app.shown_task.is_none() && !app.is_waiting() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never done");
        app.tick();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    finish_transfer(app);
    app.tick();
}

fn app_on(folder: &std::path::Path, names: &[&str], cursor: &str) -> App {
    for name in names {
        std::fs::write(folder.join(name), name).unwrap();
    }
    let mut app = app_in(folder);
    let path = VfsPath::local(folder);
    app.active_panel_mut()
        .change_dir(&path, Some(cursor))
        .unwrap();
    app
}

fn cursor(app: &App) -> String {
    app.active_panel()
        .current()
        .map(|entry| entry.name.clone())
        .unwrap_or_default()
}

#[test]
fn the_cursor_takes_the_place_of_the_deleted_file() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_on(temp.path(), &["a.txt", "b.txt", "c.txt"], "b.txt");
    delete_all(&mut app);
    assert!(!temp.path().join("b.txt").exists());
    assert_eq!(cursor(&app), "c.txt");
}

#[test]
fn the_last_file_deleted_leaves_the_cursor_on_the_new_last() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_on(temp.path(), &["a.txt", "b.txt", "c.txt"], "c.txt");
    delete_all(&mut app);
    assert_eq!(cursor(&app), "b.txt");
}

#[test]
fn a_selection_deleted_leaves_the_cursor_on_the_first_unselected_after_it() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_on(temp.path(), &["a.txt", "b.txt", "c.txt", "d.txt"], "a.txt");
    let panel = app.active_panel_mut();
    panel.selected.insert("a.txt".to_string());
    panel.selected.insert("c.txt".to_string());
    delete_all(&mut app);
    assert!(!temp.path().join("a.txt").exists() && !temp.path().join("c.txt").exists());
    assert_eq!(cursor(&app), "b.txt");
}

/// The review of U18: FAR's `ReadFileNames` looks for the first unselected name after the cursor, not
/// after the first selected one - `a` and `c` selected, the cursor on `c`: `d`, not `b`.
#[test]
fn a_selection_deleted_leaves_the_cursor_on_the_first_unselected_after_the_cursor() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_on(temp.path(), &["a.txt", "b.txt", "c.txt", "d.txt"], "c.txt");
    let panel = app.active_panel_mut();
    panel.selected.insert("a.txt".to_string());
    panel.selected.insert("c.txt".to_string());
    delete_all(&mut app);
    assert!(!temp.path().join("a.txt").exists() && !temp.path().join("c.txt").exists());
    assert_eq!(cursor(&app), "d.txt");
}

/// The cursor on a name left unselected stays on it (FAR's `GoToFile(strCurName)`).
#[test]
fn a_selection_deleted_leaves_an_unselected_cursor_where_it_was() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_on(temp.path(), &["a.txt", "b.txt", "c.txt", "d.txt"], "b.txt");
    let panel = app.active_panel_mut();
    panel.selected.insert("a.txt".to_string());
    panel.selected.insert("c.txt".to_string());
    delete_all(&mut app);
    assert_eq!(cursor(&app), "b.txt");
}

#[test]
fn the_other_panel_inside_the_deleted_folder_goes_to_this_panel_s_folder() {
    let temp = tempfile::tempdir().unwrap();
    let inner = temp.path().join("sub").join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(inner.join("x.txt"), "x").unwrap();
    let mut app = app_on(temp.path(), &["a.txt"], "sub");
    let other = app.active.other().index();
    app.panels[other]
        .change_dir(&VfsPath::local(&inner), None)
        .unwrap();
    delete_all(&mut app);
    assert!(!temp.path().join("sub").exists());
    assert_eq!(app.passive_panel().path, VfsPath::local(temp.path()));
}
