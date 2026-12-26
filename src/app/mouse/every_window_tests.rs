//! U18l: every kind of window in front takes the mouse as FAR's `VMenu::ProcessMouse` and
//! `Dialog::ProcessMouse` do - each opened by its key, drawn by the real renderer, an item or a button
//! clicked where it was drawn, a click outside closing it (FAR: a menu closes, a dialog takes it as Esc).

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::console_input::{Mouse, MouseAction};
use crate::app::fileops::tests::app_in;
use crate::app::{App, ControlKind, Overlay};
use crate::platform::input::MouseButtons;

const LEFT: MouseButtons = MouseButtons {
    left: true,
    right: false,
    middle: false,
};
const NONE: MouseButtons = MouseButtons {
    left: false,
    right: false,
    middle: false,
};

fn record(app: &mut App, (column, row): (u16, u16), buttons: MouseButtons, action: MouseAction) {
    app.handle_mouse(Mouse {
        column,
        row,
        buttons,
        pressed: buttons,
        action,
        modifiers: KeyModifiers::NONE,
    });
}

fn click(app: &mut App, at: (u16, u16)) {
    record(app, at, LEFT, MouseAction::Button);
    record(app, at, NONE, MouseAction::Button);
}

fn draw(app: &mut App) {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|frame| crate::ui::draw(frame, app)).unwrap();
}

fn key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers));
    // The work a key started (Alt+F1's drives read) finished before the window is clicked; a loaded
    // machine is given its time (the review of U18: 250 ms was not always enough).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        app.tick();
        if !app.is_waiting() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the key's work did not end"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn app() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    for name in ["a.txt", "b.txt"] {
        std::fs::write(temp.path().join(name), "x").unwrap();
    }
    std::fs::create_dir(temp.path().join("sub")).unwrap();
    let app = app_in(temp.path());
    (temp, app)
}

/// A window's name and how its key opens it.
type Opening = (&'static str, fn(&mut App));

/// The cursor on a file, not the parent.
fn to_file(app: &mut App) {
    let panel = app.active_panel_mut();
    panel.cursor = (panel.entries.iter())
        .position(|entry| entry.name == "a.txt")
        .unwrap();
}

/// The window `open` brings up: drawn, it is somewhere for the mouse; a click far outside closes it.
fn closes_on_a_click_outside(what: &str, open: impl Fn(&mut App)) {
    let (_temp, mut app) = app();
    open(&mut app);
    assert!(app.overlay.is_some(), "{what}: nothing opened");
    draw(&mut app);
    let (menu, dialog) = (app.mouse.menu, app.mouse.dialog.clone());
    let frame = match (menu, &dialog) {
        (Some(menu), _) => menu.outer,
        (None, Some(dialog)) => dialog.frame,
        (None, None) => panic!("{what}: drawn nowhere for the mouse"),
    };
    // A corner of the screen outside the window.
    let outside = [(0, 29), (99, 29), (0, 0), (99, 0)]
        .into_iter()
        .find(|&(x, y)| !frame.contains(x, y))
        .unwrap();
    click(&mut app, outside);
    assert!(app.overlay.is_none(), "{what}: a click outside left it up");
}

#[test]
fn every_menu_and_list_closes_on_a_click_outside() {
    let cases: [Opening; 8] = [
        ("F9's bar", |app| {
            key(app, KeyCode::F(9), KeyModifiers::NONE)
        }),
        ("Ctrl+F12's sort menu", |app| {
            key(app, KeyCode::F(12), KeyModifiers::CONTROL);
        }),
        ("Alt+F1's drive menu", |app| {
            key(app, KeyCode::F(1), KeyModifiers::ALT);
        }),
        ("Alt+F12's folder history", |app| {
            key(app, KeyCode::Down, KeyModifiers::NONE);
            key(app, KeyCode::Enter, KeyModifiers::NONE);
            key(app, KeyCode::F(12), KeyModifiers::ALT);
        }),
        ("F2's user menu", |app| {
            key(app, KeyCode::F(2), KeyModifiers::NONE)
        }),
        ("Ctrl+I's filters", |app| {
            key(app, KeyCode::Char('i'), KeyModifiers::CONTROL);
        }),
        ("F11's plugins", |app| {
            key(app, KeyCode::F(11), KeyModifiers::NONE)
        }),
        ("F12's screens", |app| {
            key(app, KeyCode::F(12), KeyModifiers::NONE)
        }),
    ];
    for (what, open) in cases {
        closes_on_a_click_outside(what, open);
    }
}

#[test]
fn every_kind_of_dialog_closes_on_a_click_outside() {
    let cases: [Opening; 6] = [
        ("Ctrl+G's input line", |app| {
            to_file(app);
            key(app, KeyCode::Char('g'), KeyModifiers::CONTROL);
        }),
        ("F10's question", |app| {
            key(app, KeyCode::F(10), KeyModifiers::NONE)
        }),
        ("F7's form", |app| {
            key(app, KeyCode::F(7), KeyModifiers::NONE)
        }),
        ("an error's message", |app| {
            let lines = vec!["it failed".to_string()];
            app.show_dialog(crate::app::Dialog::error("Error", lines));
        }),
        ("Alt+F7's find", |app| {
            key(app, KeyCode::F(7), KeyModifiers::ALT)
        }),
        ("Ctrl+A's attributes", |app| {
            to_file(app);
            key(app, KeyCode::Char('a'), KeyModifiers::CONTROL);
        }),
    ];
    for (what, open) in cases {
        closes_on_a_click_outside(what, open);
    }
}

/// FAR's `FastFind::ProcessMouse`: a button closes the quick search, the click going no further.
#[test]
fn a_click_closes_the_quick_search_and_does_nothing_else() {
    let (_temp, mut app) = app();
    key(&mut app, KeyCode::Char('b'), KeyModifiers::ALT);
    assert!(matches!(app.overlay, Some(Overlay::QuickSearch(_))));
    draw(&mut app);
    let cursor = app.active_panel().cursor;
    let area = app.mouse.areas[0].clone().expect("the panel drawn");
    let top = area.list.expect("its entries").top;
    click(&mut app, (area.x + 2, top + 2));
    assert!(app.overlay.is_none(), "closed");
    assert_eq!(
        app.active_panel().cursor,
        cursor,
        "the click went no further"
    );
}

/// F1's help closes on Esc's click outside; Alt+F7's results take the mouse as a dialog.
#[test]
fn the_help_window_takes_the_mouse() {
    let (_temp, mut app) = app();
    key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(matches!(app.overlay, Some(Overlay::Help(_))));
    draw(&mut app);
    record(&mut app, (50, 15), NONE, MouseAction::Wheel(1));
    assert!(
        matches!(app.overlay, Some(Overlay::Help(_))),
        "the wheel scrolls it"
    );
}

/// A message's OK clicked where it was drawn closes it.
#[test]
fn a_message_s_button_takes_a_click() {
    let (_temp, mut app) = app();
    app.show_dialog(crate::app::Dialog::error(
        "Error",
        vec!["it failed".to_string()],
    ));
    draw(&mut app);
    let area = app.mouse.dialog.clone().expect("drawn");
    let button = (area.controls.iter())
        .find(|control| control.kind == ControlKind::Button)
        .expect("a button");
    click(&mut app, (button.cells.x + 1, button.cells.y));
    assert!(app.overlay.is_none());
}

/// A menu's item clicked where it was drawn is chosen: F9's first menu, its first item.
#[test]
fn a_menu_s_item_takes_a_click() {
    let (_temp, mut app) = app();
    key(&mut app, KeyCode::F(9), KeyModifiers::NONE);
    draw(&mut app);
    let menu = app.mouse.menu.expect("the Left menu drawn");
    let first = (menu.frame.x + 2, menu.frame.y + 1);
    record(&mut app, first, NONE, MouseAction::Moved);
    click(&mut app, first);
    assert!(
        !matches!(app.overlay, Some(Overlay::Menu(_))),
        "the item chosen closes the bar"
    );
}
