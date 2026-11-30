use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::Command;
use crate::app::command::Side;
use crate::help::HelpFile;
use crate::settings::Settings;

/// The shipped help files.
fn shipped() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/help")
}

/// An app in a folder of a few files whose program's folder has the shipped help files.
fn app() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    for name in ["alpha.txt", "beta.txt"] {
        std::fs::write(temp.path().join(name), "x").unwrap();
    }
    let place = crate::lang::Place {
        program: shipped(),
        settings: temp.path().join("settings"),
    };
    crate::lang::start("English", "English", place, "en");
    let app = App::new(temp.path(), 100, 40, &Settings::default());
    (temp, app)
}

fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers));
}

fn shown_topic(app: &App) -> Option<String> {
    match &app.overlay {
        Some(Overlay::Help(window)) => Some(window.place.topic.clone()),
        _ => None,
    }
}

#[test]
fn every_topic_the_program_names_is_in_each_shipped_file() {
    for name in ["NovaEng.hlf", "NovaRus.hlf"] {
        let file = HelpFile::read(&shipped().join(name)).expect(name);
        for topic in Topic::ALL {
            assert!(file.has_topic(topic.name()), "{name}: {topic:?}");
        }
    }
}

#[test]
fn f1_in_fast_find_shows_its_topic_and_esc_gives_the_box_back() {
    let (_temp, mut app) = app();
    press(&mut app, KeyCode::Char('a'), KeyModifiers::ALT);
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(shown_topic(&app).as_deref(), Some("FastFind"));
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    let Some(Overlay::QuickSearch(search)) = &app.overlay else {
        panic!("the fast find box back");
    };
    assert_eq!(search.text, "a");
}

#[test]
fn f1_in_the_sort_menu_and_on_a_failed_command_shows_their_topics() {
    let (_temp, mut app) = app();
    app.execute(Command::SortMenu(Side::Left));
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(shown_topic(&app).as_deref(), Some("PanelCmdSort"));
    app.overlay = None;
    let error = std::io::Error::from(std::io::ErrorKind::NotFound);
    let failure = crate::platform::process::ExecuteFailure::CannotExecute {
        interpreter: false,
        error,
    };
    app.show_run_failure("nothing-here.exe", failure);
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(shown_topic(&app).as_deref(), Some("ErrCannotExecute"));
}

#[test]
fn f1_on_the_panels_shows_the_contents_and_one_with_no_topic_keeps_its_key() {
    let (_temp, mut app) = app();
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(shown_topic(&app).as_deref(), Some("Contents"));
    app.overlay = None;
    app.show_dialog(Dialog::message("Plain", vec!["no topic".to_string()]));
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(
        matches!(&app.overlay, Some(Overlay::Dialog(Dialog::Message { title, .. })) if title == "Plain"),
        "the message stays, no help"
    );
}
