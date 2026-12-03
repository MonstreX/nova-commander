//! U6l: Alt+F9 (FAR's `Manager::ProcessKey` `KEY_ALTF9`, `SetVideoMode`) in every window, a dialog's
//! too, and Commands > Video mode; the console's window counted instead of changed.

use super::*;
use crate::app::command::Command;

fn toggles() -> usize {
    VIDEO_MODE_TOGGLES.with(std::cell::Cell::get)
}

fn alt_f9(app: &mut App) {
    press(app, KeyCode::F(9), KeyModifiers::ALT);
}

#[test]
fn alt_f9_toggles_the_window_from_the_panels_the_editor_and_a_dialog() {
    let (_temp, mut app, a, _) = two_files();
    let before = toggles();
    alt_f9(&mut app);
    assert_eq!(toggles(), before + 1, "the panels");
    assert_eq!(front(&app), "Panels");
    assert!(app.overlay.is_none(), "no menu nor dialog of its own");

    app.edit_file(&a, false);
    settle(&mut app);
    alt_f9(&mut app);
    assert_eq!(toggles(), before + 2, "the editor");
    assert_eq!(front(&app), "Edit a.txt");
    let Screen::Editor(editor) = &app.screen else {
        panic!("no editor");
    };
    assert!(!editor.text.is_changed(), "nothing typed into the text");

    press(&mut app, KeyCode::F(7), KeyModifiers::NONE);
    let asked = app.overlay.is_some();
    alt_f9(&mut app);
    assert_eq!(toggles(), before + 3, "over whatever is up");
    assert_eq!(app.overlay.is_some(), asked, "what was up stays up");
}

/// Alt+F9 in the viewer, over the menu bar and in a plugin's window (which never hears it); Alt+F9 with
/// Shift or Ctrl is another key.
#[test]
fn alt_f9_toggles_the_window_from_the_viewer_a_menu_and_a_plugins_window() {
    use crate::plugin_host::plugin_window::{WindowMessage, WindowRequest};
    let (_temp, mut app, a, _) = two_files();
    let before = toggles();
    press(
        &mut app,
        KeyCode::F(9),
        KeyModifiers::ALT | KeyModifiers::SHIFT,
    );
    press(
        &mut app,
        KeyCode::F(9),
        KeyModifiers::ALT | KeyModifiers::CONTROL,
    );
    assert_eq!(toggles(), before, "other keys");
    app.overlay = None;

    app.view_file(&a, false);
    alt_f9(&mut app);
    assert_eq!(toggles(), before + 1, "the viewer");
    assert_eq!(front(&app), "View a.txt");
    app.close_window();

    press(&mut app, KeyCode::F(9), KeyModifiers::NONE);
    assert!(app.overlay.is_some(), "the menu bar");
    alt_f9(&mut app);
    assert_eq!(toggles(), before + 2, "over the menu");
    assert!(app.overlay.is_some(), "the menu stays");
    app.overlay = None;

    let (talk, heard) = std::sync::mpsc::channel();
    let request = WindowRequest {
        title: "Pictures".to_string(),
        help: None,
    };
    app.open_plugin_window("pictures".to_string(), request, talk);
    let heard_before: Vec<WindowMessage> = heard.try_iter().collect();
    assert_eq!(heard_before.len(), 2, "its start and first draw");
    alt_f9(&mut app);
    assert_eq!(toggles(), before + 3, "a plugin's window");
    assert_eq!(front(&app), "Plugin Pictures");
    assert!(heard.try_recv().is_err(), "the plugin hears nothing of it");
}

#[test]
fn commands_video_mode_toggles_the_window() {
    let (_temp, mut app, _, _) = two_files();
    let before = toggles();
    app.execute(Command::VideoMode);
    assert_eq!(toggles(), before + 1);
}
