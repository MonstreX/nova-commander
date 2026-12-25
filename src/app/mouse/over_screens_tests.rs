//! A window over the editor or the viewer takes the mouse, drawn by the real renderer and clicked where
//! its buttons are (the owner 2026-12-25: "в редакторе на диалоге выхода не работает мышь - нельзя
//! нажать кнопку. и возможно это не единственное место").

use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::console_input::{Mouse, MouseAction};
use crate::app::fileops::tests::app_in;
use crate::app::{App, ControlKind, Dialog, Overlay, Screen};
use crate::platform::input::MouseButtons;

fn record(app: &mut App, (column, row): (u16, u16), left: bool) {
    let buttons = MouseButtons {
        left,
        right: false,
        middle: false,
    };
    app.handle_mouse(Mouse {
        column,
        row,
        buttons,
        pressed: buttons,
        action: MouseAction::Button,
        modifiers: KeyModifiers::NONE,
    });
}

/// The screen drawn as the console shows it: the windows' places recorded for the mouse.
fn draw(app: &mut App) {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|frame| crate::ui::draw(frame, app)).unwrap();
}

/// The button `index` of the dialog in front clicked: pressed and let go on it.
fn click_button(app: &mut App, index: usize) {
    draw(app);
    let area = app.mouse.dialog.clone().expect("a dialog drawn");
    let button = (area.controls.iter())
        .find(|control| control.kind == ControlKind::Button && control.index == index)
        .unwrap_or_else(|| panic!("no button {index}: {:?}", area.controls));
    let at = (button.cells.x + 1, button.cells.y);
    record(app, at, true);
    record(app, at, false);
}

fn settle(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.tick();
        let ready = match &mut app.screen {
            Screen::Editor(editor) => {
                editor.text.room.set((40, 5));
                editor.text.place().is_some()
            }
            _ => true,
        };
        if ready && !app.is_waiting() {
            return;
        }
        assert!(Instant::now() < deadline, "never done");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The editor's "File has been modified. Save?" on Esc: No clicked leaves without saving.
#[test]
fn the_editor_s_save_question_takes_a_click() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("text.txt");
    std::fs::write(&path, "old").unwrap();
    let mut app = app_in(temp.path());
    app.edit_file(&path, false);
    settle(&mut app);
    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    settle(&mut app);
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(matches!(
        app.overlay,
        Some(Overlay::Dialog(Dialog::Confirm { .. }))
    ));
    click_button(&mut app, 1);
    settle(&mut app);
    assert!(app.overlay.is_none(), "the question answered");
    assert!(matches!(app.screen, Screen::Panels), "the editor left");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "old", "not saved");
}

/// Any message over the viewer: its OK clicked closes it.
#[test]
fn a_message_over_the_viewer_takes_a_click() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("text.txt");
    std::fs::write(&path, "text").unwrap();
    let mut app = app_in(temp.path());
    app.view_file(&path, false);
    settle(&mut app);
    assert!(matches!(app.screen, Screen::Viewer(_)));
    app.show_dialog(Dialog::message("Viewer", vec!["a note".to_string()]));
    click_button(&mut app, 0);
    assert!(app.overlay.is_none(), "OK clicked");
    assert!(matches!(app.screen, Screen::Viewer(_)), "the viewer stays");
}
