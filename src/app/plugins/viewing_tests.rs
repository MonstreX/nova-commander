//! U13a: an archive's pictures through the program - the archive's and the pictures' plugins as they
//! are shipped, each test's own names (the providers' list is the program's).
#![cfg(any(windows, target_os = "linux"))]

use std::time::{Duration, Instant};

use super::*;
use crate::app::fileops::tests::app_in;
use crate::app::quick_view::Showing;
use crate::app::{Screen, plugin_window::PluginWindow};
use crate::plugin_host::PluginHost;
use crate::plugin_host::tests::install_shipped;
use crate::vfs::VfsPath;
use archive::support::zip_of;

/// The smallest PNG: one grey pixel.
const PNG: [u8; 67] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 0x3a, 0x7e, 0x9b, 0x55, 0, 0, 0, 0x0a, 0x49, 0x44, 0x41, 0x54,
    0x78, 0x9c, 0x63, 0x60, 0, 0, 0, 2, 0, 1, 0x48, 0xaf, 0xa4, 0x71, 0, 0, 0, 0, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

fn tick_until(app: &mut App, done: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(app) {
        assert!(Instant::now() < deadline, "not in time");
        app.tick();
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The program in a zip of one.png, text.txt and two.png, the pictures plugin's F3 `hooked`.
struct Fixture {
    _plugins: tempfile::TempDir,
    _files: tempfile::TempDir,
    app: App,
}

fn in_zip(name: &str, hooked: bool) -> Fixture {
    let plugins = tempfile::tempdir().unwrap();
    let (archives, pictures) = (format!("{name}arc"), format!("{name}pic"));
    install_shipped(plugins.path(), "archive", &archives);
    install_shipped(plugins.path(), "pictures", &pictures);
    let files = tempfile::tempdir().unwrap();
    let zip = zip_of(&[("one.png", &PNG), ("text.txt", b"text"), ("two.png", &PNG)]);
    std::fs::write(files.path().join("a.zip"), &zip).unwrap();
    let mut settings = serde_json::Map::new();
    let hook = if hooked { "1" } else { "0" };
    settings.insert(format!("plugins.{pictures}.settings.HookView"), hook.into());
    let host = PluginHost::load(
        plugins.path(),
        &plugins.path().join("Logs"),
        &settings,
        &|_| true,
    );
    let mut app = app_in(plugins.path());
    app.set_plugins(host);
    app.panels[0]
        .change_dir(&VfsPath::local(files.path()), Some("a.zip"))
        .unwrap();
    app.active = Side::Left;
    tick_until(&mut app, |app| {
        app.panels.iter().all(|panel| panel.reading().is_none())
            && (app.plugins.host.plugins.iter()).all(|plugin| !plugin.file_masks.is_empty())
    });
    press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    tick_until(&mut app, |app| {
        let panel = &app.panels[0];
        panel.reading().is_none()
            && panel.path.provider().is_some()
            && app.plugins.key_wait.is_none()
    });
    point(&mut app, "one.png");
    Fixture {
        _plugins: plugins,
        _files: files,
        app,
    }
}

fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers));
}

fn point(app: &mut App, name: &str) {
    let panel = &mut app.panels[0];
    panel.cursor = (panel.entries.iter())
        .position(|entry| entry.name == name)
        .unwrap();
}

fn window(app: &App) -> Option<&PluginWindow> {
    match &app.screen {
        Screen::Plugin(window) => Some(window),
        _ => None,
    }
}

/// Waits until `folder` is deleted.
fn until_gone(folder: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while folder.exists() {
        assert!(Instant::now() < deadline, "{} stays", folder.display());
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// F3 with the plugin's hook on: its window on the copy; the next picture comes out of the archive
/// behind it, the text passed by; closed, the cursor on the last one shown and every copy gone.
#[test]
fn f3_on_an_archives_picture_shows_it_and_goes_through_the_others() {
    let mut fixture = in_zip("viewpaging", true);
    let app = &mut fixture.app;
    press(app, KeyCode::F(3), KeyModifiers::NONE);
    tick_until(app, |app| {
        window(app).is_some_and(|window| window.title.contains("one.png"))
    });
    assert!(app.extracted.is_empty(), "not the program's viewer's");
    let first = app.viewed_copies().collect::<Vec<_>>();
    assert_eq!(first.len(), 1, "the copy F3 made");
    press(app, KeyCode::PageDown, KeyModifiers::NONE);
    tick_until(app, |app| {
        window(app).is_some_and(|window| window.title.contains("two.png"))
    });
    let copies = app.plugin_copies();
    assert!(copies.len() >= 2, "and the next one's: {copies:?}");
    press(app, KeyCode::Esc, KeyModifiers::NONE);
    tick_until(app, |app| {
        matches!(app.screen, Screen::Panels)
            && app.plugins.key_wait.is_none()
            && app.plugins.key_late.is_empty()
    });
    let current = app.panels[0].current().map(|entry| entry.name.clone());
    assert_eq!(current.as_deref(), Some("two.png"));
    assert!(app.extracted.is_empty(), "no viewer after it");
    copies.iter().for_each(|folder| until_gone(folder));
}

/// The plugin passes F3 on (its hook off, as it comes): the program's viewer on the same copy.
#[test]
fn f3_passed_on_is_the_programs_viewer_on_the_copy() {
    let mut fixture = in_zip("viewpassed", false);
    let app = &mut fixture.app;
    press(app, KeyCode::F(3), KeyModifiers::NONE);
    tick_until(app, |app| matches!(app.screen, Screen::Viewer(_)));
    assert_eq!(app.extracted.len(), 1, "one copy, the viewer's now");
    let folder = app.extracted[0].folder.clone();
    assert!(app.extracted[0].copy.is_file(), "not deleted under it");
    app.screen = Screen::Panels;
    app.pump_extracted();
    until_gone(&folder);
}

/// Ctrl+Shift+F3 is the program's viewer whatever the plugins show.
#[test]
fn the_programs_own_viewer_asks_no_plugin() {
    let mut fixture = in_zip("viewinternal", true);
    let app = &mut fixture.app;
    press(
        app,
        KeyCode::F(3),
        KeyModifiers::CONTROL | KeyModifiers::SHIFT,
    );
    tick_until(app, |app| matches!(app.screen, Screen::Viewer(_)));
    assert_eq!(app.extracted.len(), 1);
}

/// Ctrl+Q on an archive's picture: drawn by the plugin from a copy, which goes with the view.
#[test]
fn the_quick_view_draws_an_archives_picture() {
    let mut fixture = in_zip("viewquick", false);
    let app = &mut fixture.app;
    press(app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    let drawn = |app: &App| {
        let shown = (app.quick_view.as_ref()).and_then(|view| view.shown.as_ref());
        shown.is_some_and(
            |shown| matches!(&shown.what, Showing::Plugin { shown, .. } if shown.frame.is_some()),
        )
    };
    tick_until(app, drawn);
    let copies = app.plugin_copies();
    assert_eq!(copies.len(), 1);
    let copy = std::fs::read(copies[0].join("one.png")).unwrap();
    assert_eq!(copy, PNG, "the archive's picture, whole");
    // A text has no plugin: the program's own quick view, the picture's copy gone.
    point(app, "text.txt");
    tick_until(app, |app| !drawn(app));
    until_gone(&copies[0]);
}

#[test]
fn only_a_window_that_is_up_gets_a_panels_file() {
    let mut fixture = in_zip("viewnowindow", false);
    let app = &mut fixture.app;
    assert_eq!(
        app.window_file("viewnowindowpic", Side::Left, "one.png"),
        PanelFile::Lost,
        "no window to keep the copy"
    );
}

/// A grey picture of `side` by `side` points as a BMP: 24 bits a point, no compression.
fn big_bmp(side: u16) -> Vec<u8> {
    let row = (usize::from(side) * 3).next_multiple_of(4);
    let bytes = u32::try_from(row * usize::from(side)).unwrap();
    let mut file = b"BM".to_vec();
    file.extend((54 + bytes).to_le_bytes());
    file.extend([0; 4]);
    file.extend(54u32.to_le_bytes());
    file.extend(40u32.to_le_bytes());
    file.extend(u32::from(side).to_le_bytes());
    file.extend(u32::from(side).to_le_bytes());
    file.extend([1, 0, 24, 0, 0, 0, 0, 0]);
    file.extend(bytes.to_le_bytes());
    file.extend([0; 16]);
    file.resize(54 + row * usize::from(side), 0x80);
    file
}

/// The plugin let go (`unload:`, the program's end) while its thread decodes: the thread must not come
/// back into a library that is gone (it broke the program, 0xC0000005).
#[test]
fn a_plugin_let_go_while_it_decodes_does_not_break_the_program() {
    let mut fixture = in_zip("letgo", true);
    let folder = fixture._files.path().to_path_buf();
    std::fs::write(folder.join("big.bmp"), big_bmp(4000)).unwrap();
    let app = &mut fixture.app;
    app.panels[0]
        .change_dir(&VfsPath::local(&folder), Some("big.bmp"))
        .unwrap();
    tick_until(app, |app| app.panels[0].reading().is_none());
    point(app, "big.bmp");
    press(app, KeyCode::F(3), KeyModifiers::NONE);
    tick_until(app, |app| window(app).is_some());
    drop(fixture);
    // The thread's time to end: a library let go under it ends the tests here.
    std::thread::sleep(Duration::from_millis(700));
}
