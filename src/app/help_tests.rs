use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::console_input::{Mouse, MouseAction};
use crate::app::{Command, Dialog};
use crate::platform::input::MouseButtons;
use crate::settings::Settings;

const FILE: &str = ".Language=English,English\n\
@Contents\n$^#The program#\n ~One~@One@ and ~Two~@Two@ and ~Gone~@Gone@\n\n\
@One\n$ #One topic#\n first, ~to two~@Two@\n\n\
@Two\n$ #Two topic#\n second\n find me here\n\n\
@Help\n$ #How to use help#\n keys\n\n\
@Long\n$ #Long#\n~A~@One@\n";

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// An app whose program's folder (a temporary one) has the help file `text`, 100 by 40.
fn app_with(temp: &tempfile::TempDir, text: &str) -> App {
    let program = temp.path().join("program");
    std::fs::create_dir_all(&program).unwrap();
    std::fs::write(program.join("NovaEng.hlf"), text).unwrap();
    let place = crate::lang::Place {
        program,
        settings: temp.path().join("settings"),
    };
    crate::lang::start("English", "English", place, "en");
    App::new(temp.path(), 100, 40, &Settings::default())
}

fn window(app: &App) -> &HelpWindow {
    let Some(Overlay::Help(window)) = &app.overlay else {
        panic!("no help");
    };
    window
}

fn selected(app: &App) -> Option<String> {
    let window = window(app);
    (window.place.selected)
        .and_then(|at| window.links.get(at))
        .map(|link| link.topic.clone())
}

#[test]
fn f1_opens_the_contents_in_fars_window_and_esc_closes_it() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    let shown = window(&app);
    assert!(shown.shown);
    assert_eq!(shown.place.topic, "Contents");
    assert_eq!(
        (
            shown.frame.x,
            shown.frame.y,
            shown.frame.width,
            shown.frame.height
        ),
        (4, 2, 92, 36),
        "FAR's {{4, 2, ScrX - 4, ScrY - 2}}"
    );
    assert_eq!(shown.page.fixed, 1);
    assert_eq!(
        selected(&app).as_deref(),
        Some("One"),
        "the first link chosen"
    );
    app.handle_key(key(KeyCode::Esc));
    assert!(app.overlay.is_none());
}

#[test]
fn tab_chooses_the_links_enter_follows_one_and_bs_comes_back() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(selected(&app).as_deref(), Some("Two"));
    app.handle_key(key(KeyCode::BackTab));
    assert_eq!(selected(&app).as_deref(), Some("One"));
    app.handle_key(key(KeyCode::BackTab));
    assert_eq!(
        selected(&app).as_deref(),
        Some("One"),
        "none before it: as it was"
    );
    app.handle_key(key(KeyCode::Tab));
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(window(&app).place.topic, "Two");
    app.handle_key(key(KeyCode::Backspace));
    assert_eq!(window(&app).place.topic, "Contents");
    assert_eq!(
        selected(&app).as_deref(),
        Some("Two"),
        "the place it was left at"
    );
    app.handle_key(KeyEvent::new(KeyCode::F(1), KeyModifiers::ALT));
    assert!(app.overlay.is_none(), "nothing before: the help closes");
}

#[test]
fn a_topic_not_found_is_told_and_the_window_stays_where_it_was() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    app.handle_key(key(KeyCode::Tab));
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(selected(&app).as_deref(), Some("Gone"));
    app.handle_key(key(KeyCode::Enter));
    let Some(Dialog::Message { lines, .. }) = &window(&app).message else {
        panic!("no message");
    };
    assert_eq!(lines, &["Requested help topic not found:", "Gone"]);
    app.handle_key(key(KeyCode::Enter));
    assert!(window(&app).message.is_none());
    assert_eq!(window(&app).place.topic, "Contents");
}

#[test]
fn f1_how_to_use_help_and_shift_f1_the_contents() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    app.handle_key(key(KeyCode::F(1)));
    assert_eq!(window(&app).place.topic, "Help");
    app.handle_key(KeyEvent::new(KeyCode::F(1), KeyModifiers::SHIFT));
    assert_eq!(window(&app).place.topic, "Contents");
    app.handle_key(key(KeyCode::Backspace));
    assert_eq!(window(&app).place.topic, "Help");
}

#[test]
fn the_help_over_a_dialog_gives_it_back_as_it_was() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.show_dialog(Dialog::message("Under", vec!["kept".to_string()]));
    app.open_help(":Two");
    assert_eq!(window(&app).place.topic, "Two");
    app.handle_key(key(KeyCode::F(10)));
    let Some(Overlay::Dialog(Dialog::Message { title, .. })) = &app.overlay else {
        panic!("the dialog under it");
    };
    assert_eq!(title, "Under");
}

#[test]
fn no_help_file_or_no_topic_is_told_and_closes_with_its_message() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    std::fs::remove_file(temp.path().join("program").join("NovaEng.hlf")).unwrap();
    app.execute(Command::Help);
    let Some(Dialog::Message { lines, .. }) = &window(&app).message else {
        panic!("no message");
    };
    assert_eq!(lines[0], "Cannot open the file");
    assert!(!window(&app).shown);
    app.handle_key(key(KeyCode::Enter));
    assert!(app.overlay.is_none());

    let mut app = app_with(&temp, FILE);
    app.open_help("Nowhere");
    assert!(window(&app).message.is_some());
    app.handle_key(key(KeyCode::Esc));
    assert!(app.overlay.is_none());
}

#[test]
fn f7_finds_the_topics_with_the_text_as_links() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    app.handle_key(key(KeyCode::F(7)));
    assert!(window(&app).search.is_some());
    for ch in "find me".chars() {
        app.handle_key(key(KeyCode::Char(ch)));
    }
    app.handle_key(key(KeyCode::Enter));
    let shown = window(&app);
    assert!(shown.search.is_none());
    assert_eq!(shown.page.lines, ["^ #find me#", "   ~Two topic~@Two@"]);
    assert_eq!(selected(&app).as_deref(), Some("Two"));
    assert_eq!(
        app.remembered.help_search.text, "find me",
        "kept for the next"
    );
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(window(&app).place.topic, "Two");
}

#[test]
fn f5_fills_the_screen_and_is_kept() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    app.handle_key(key(KeyCode::F(5)));
    let frame = window(&app).frame;
    assert_eq!(
        (frame.x, frame.y, frame.width, frame.height),
        (0, 0, 100, 40)
    );
    assert!(app.to_settings().dialog_switches.help_full_screen);
    app.handle_key(key(KeyCode::Esc));
    app.execute(Command::Help);
    assert!(window(&app).full_screen, "the next help as it was left");
}

/// A topic longer than its window: the lines scroll, the link chosen follows the screen.
#[test]
fn the_keys_scroll_a_long_topic_and_keep_a_link_on_the_screen() {
    let temp = tempfile::tempdir().unwrap();
    let body: String = (0..100).map(|line| format!("@-\nline {line}\n")).collect();
    let text = format!("{FILE}@Many\n$ #Many#\n ~top~@One@\n{body} ~bottom~@Two@\n");
    let mut app = app_with(&temp, &text);
    app.open_help(":Many");
    let height = window(&app).body_height();
    assert_eq!(height, 36 - 2 - 2, "the title and its line off the body");
    assert_eq!(selected(&app).as_deref(), Some("One"));
    app.handle_key(key(KeyCode::PageDown));
    assert_eq!(window(&app).place.top, height - 1);
    assert_eq!(selected(&app), None, "no link on that screen");
    app.handle_key(key(KeyCode::End));
    assert_eq!(window(&app).place.top, window(&app).max_top());
    assert_eq!(selected(&app).as_deref(), Some("Two"));
    app.handle_key(key(KeyCode::Home));
    assert_eq!(window(&app).place.top, 0);
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(
        selected(&app).as_deref(),
        Some("Two"),
        "Tab scrolls to the next link"
    );
    assert_eq!(window(&app).place.top, window(&app).max_top());
    app.handle_key(key(KeyCode::Up));
    assert_eq!(window(&app).place.top, window(&app).max_top() - 1);
}

fn mouse(column: u16, row: u16, left: bool, action: MouseAction) -> Mouse {
    let buttons = MouseButtons {
        left,
        right: false,
        middle: false,
    };
    Mouse {
        column,
        row,
        buttons,
        pressed: buttons,
        action,
        modifiers: KeyModifiers::NONE,
    }
}

#[test]
fn a_click_on_a_link_follows_it_and_one_outside_closes_the_help() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    // " ~One~@One@ and ~Two~@Two@": "Two" at the canvas's columns 9-11, the body's first row
    // under the title and its line (the window's row 3).
    let (column, row) = (4 + 1 + 10, 2 + 3);
    app.handle_mouse(mouse(column, row, true, MouseAction::Button));
    assert_eq!(selected(&app).as_deref(), Some("Two"));
    app.handle_mouse(mouse(column, row, false, MouseAction::Button));
    assert_eq!(window(&app).place.topic, "Two");
    app.handle_mouse(mouse(0, 0, true, MouseAction::Button));
    assert!(app.overlay.is_none());
}
