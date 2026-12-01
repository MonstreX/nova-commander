//! HlfViewer as shipped (H1e): its F1 taken before the editor's (API 14's first keys) shows the
//! help file's topic at the cursor, as last saved, with the changes not saved yet or saved first; in
//! another file F1 is the editor's own.
#![cfg(any(windows, target_os = "linux"))]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::fileops::tests::app_in;
use crate::app::help::HelpWindow;
use crate::app::{App, Overlay, Screen};

const FILE: &str = ".Language=English,English\r\n\r\n@Contents\r\n$ #Draft#\r\n text\r\n\r\n\
                    @Second\r\n$ #Second topic#\r\n more\r\n";

/// HlfViewer installed with `settings` (`Style`), the editor up on `name` with `text`.
fn editing(style: i64, name: &str, text: &str) -> (tempfile::TempDir, App, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    crate::plugin_host::tests::install_shipped(temp.path(), "hlfviewer", "hlfviewer");
    let path = temp.path().join(name);
    std::fs::write(&path, text).unwrap();
    let mut settings = serde_json::Map::new();
    let key = "plugins.hlfviewer.settings.Style".to_string();
    settings.insert(key, serde_json::Value::from(style));
    // The program's folder with the shipped help: the editor's own F1 finds its topic.
    let place = crate::lang::Place {
        program: std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/help"),
        settings: temp.path().join("settings"),
    };
    crate::lang::start("English", "English", place, "en");
    let mut app = app_in(temp.path());
    let logs = temp.path().join("Logs");
    let plugins = crate::plugin_host::PluginHost::load(temp.path(), &logs, &settings, &|_| true);
    app.set_plugins(plugins);
    app.edit_file(&path, false);
    settle(&mut app);
    (temp, app, path)
}

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
}

/// Ticks until the editor is read and no plugin's call is waited for.
fn settle(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.tick();
        let ready = match &mut app.screen {
            Screen::Editor(editor) => {
                editor.text.room.set((40, 5));
                editor.text.place().is_some() && editor.text.settled()
            }
            _ => true,
        };
        let quiet = app.plugins.editor_asks.is_empty()
            && app.plugins.key_wait.is_none()
            && app.plugins.key_late.is_empty();
        if ready && !app.is_waiting() && quiet && app.overlay.is_none() {
            return;
        }
        assert!(Instant::now() < deadline, "never done");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// F1 pressed: ticks until the help is up (the plugin's call waits while it is).
fn f1_help(app: &mut App) -> &HelpWindow {
    press(app, KeyCode::F(1));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !matches!(app.overlay, Some(Overlay::Help(_))) {
        assert!(Instant::now() < deadline, "no help");
        app.tick();
        std::thread::sleep(Duration::from_millis(2));
    }
    let Some(Overlay::Help(window)) = &app.overlay else {
        unreachable!()
    };
    window
}

/// The cursor down to line `line`.
fn down_to(app: &mut App, line: usize) {
    for _ in 0..line {
        press(app, KeyCode::Down);
    }
    settle(app);
}

fn closed(app: &mut App) {
    press(app, KeyCode::Esc);
    settle(app);
}

#[test]
fn f1_in_a_help_file_shows_the_topic_the_cursor_is_in() {
    let (temp, mut app, path) = editing(0, "Draft.hlf", FILE);
    down_to(&mut app, 8);
    let window = f1_help(&mut app);
    assert_eq!(
        (window.place.folder.as_path(), window.place.topic.as_str()),
        (path.as_path(), "Second")
    );
    assert_eq!(window.page.lines[0], " #Second topic#");
    closed(&mut app);
    assert!(
        matches!(app.screen, Screen::Editor(_)),
        "back in the editor"
    );

    let other = temp.path().join("plain.txt");
    std::fs::write(&other, "text\r\n").unwrap();
    app.edit_file(&other, false);
    settle(&mut app);
    let window = f1_help(&mut app);
    assert_eq!(
        window.place.topic, "Editor",
        "another file: the editor's own F1"
    );
}

/// Typed `text` at the cursor.
fn typed(app: &mut App, text: &str) {
    for ch in text.chars() {
        press(app, KeyCode::Char(ch));
    }
    settle(app);
}

#[test]
fn the_modified_style_shows_the_changes_from_a_copy_removed_after() {
    let (_temp, mut app, path) = editing(1, "Draft.hlf", FILE);
    down_to(&mut app, 8);
    typed(&mut app, "NEW");
    let window = f1_help(&mut app);
    let copy = window.place.folder.clone();
    assert_ne!(copy, path, "a copy");
    assert_eq!(window.place.topic, "Second");
    assert!(
        window.page.lines.iter().any(|line| line.contains("NEW")),
        "{:?}",
        window.page.lines
    );
    assert!(copy.is_file());
    closed(&mut app);
    assert!(!copy.exists(), "removed once the help is closed");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), FILE, "not saved");
}

#[test]
fn the_save_first_style_saves_the_file_then_shows_it() {
    let (_temp, mut app, path) = editing(2, "Draft.hlf", FILE);
    down_to(&mut app, 8);
    typed(&mut app, "NEW");
    let window = f1_help(&mut app);
    assert_eq!(window.place.folder, path);
    assert!(
        window.page.lines.iter().any(|line| line.contains("NEW")),
        "{:?}",
        window.page.lines
    );
    closed(&mut app);
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("\r\nNEW more\r\n"), "{saved}");
}
