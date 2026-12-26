//! U18g: the gray keys as FAR's `FileList::ProcessKey` and `SelectFiles` take them, pressed as keys: by
//! the current extension or name, the mask's exclusions, folders as "Select folders" says, Ctrl+M back,
//! the parent never.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

use crate::app::dialog::Dialog;
use crate::app::{App, Overlay};

fn app_with(files: &[&str], folders: &[&str]) -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    for name in files {
        std::fs::write(temp.path().join(name), "x").unwrap();
    }
    for name in folders {
        std::fs::create_dir(temp.path().join(name)).unwrap();
    }
    let app = App::new(temp.path(), 100, 30, &crate::settings::Settings::default());
    (temp, app)
}

fn gray(app: &mut App, ch: char, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent {
        code: KeyCode::Char(ch),
        modifiers,
        kind: KeyEventKind::Press,
        state: KeyEventState::KEYPAD,
    });
}

fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers));
}

fn to(app: &mut App, name: &str) {
    let panel = app.active_panel_mut();
    panel.cursor = panel.entries.iter().position(|e| e.name == name).unwrap();
}

fn selected(app: &App) -> Vec<String> {
    let mut names: Vec<String> = app.active_panel().selected.iter().cloned().collect();
    names.sort();
    names
}

/// Gray+ with `mask` typed in its dialog, Enter.
fn select_typed(app: &mut App, ch: char, mask: &str) {
    gray(app, ch, KeyModifiers::NONE);
    let Some(Overlay::Dialog(Dialog::Form { form, .. })) = &mut app.overlay else {
        panic!("the dialog");
    };
    if let Some(crate::app::form::Control::Edit(input)) = form.control_mut(0) {
        input.set(mask);
    }
    press(app, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn ctrl_gray_plus_and_minus_take_the_current_extension() {
    let (_temp, mut app) = app_with(&["a.rs", "b.rs", "c.md", "noext"], &["x.rs"]);
    to(&mut app, "b.rs");
    gray(&mut app, '+', KeyModifiers::CONTROL);
    assert_eq!(
        selected(&app),
        ["a.rs", "b.rs"],
        "no folder without Select folders"
    );
    to(&mut app, "noext");
    gray(&mut app, '+', KeyModifiers::CONTROL);
    assert_eq!(
        selected(&app),
        ["a.rs", "b.rs", "noext"],
        "no extension: `*.`"
    );
    to(&mut app, "a.rs");
    gray(&mut app, '-', KeyModifiers::CONTROL);
    assert_eq!(selected(&app), ["noext"]);
}

#[test]
fn alt_gray_plus_takes_the_current_name() {
    let (_temp, mut app) = app_with(&["a.rs", "a.md", "ab.rs", "a"], &[]);
    to(&mut app, "a.rs");
    gray(&mut app, '+', KeyModifiers::ALT);
    assert_eq!(selected(&app), ["a", "a.md", "a.rs"]);
}

#[test]
fn a_mask_s_exclusions_are_kept_out_and_ctrl_m_brings_the_selection_back() {
    let (_temp, mut app) = app_with(&["a.rs", "b.rs", "c.md"], &[]);
    select_typed(&mut app, '+', "*.*|b*");
    assert_eq!(selected(&app), ["a.rs", "c.md"]);
    select_typed(&mut app, '-', "*.md");
    assert_eq!(selected(&app), ["a.rs"]);
    press(&mut app, KeyCode::Char('m'), KeyModifiers::CONTROL);
    assert_eq!(selected(&app), ["a.rs", "c.md"]);
}

#[test]
fn folders_as_select_folders_says_and_ctrl_gray_star_inverts_them_always() {
    let (_temp, mut app) = app_with(&["a.rs"], &["src"]);
    gray(&mut app, '*', KeyModifiers::NONE);
    assert_eq!(selected(&app), ["a.rs"]);
    gray(&mut app, '*', KeyModifiers::CONTROL);
    assert_eq!(selected(&app), ["src"]);
    gray(&mut app, '*', KeyModifiers::ALT);
    // FAR's `SELECT_INVERTFILES`: the files inverted, a selected folder let go.
    assert_eq!(selected(&app), ["a.rs"]);
    gray(&mut app, '-', KeyModifiers::SHIFT);
    for panel in &mut app.panels {
        panel.options.select_folders = true;
    }
    gray(&mut app, '+', KeyModifiers::SHIFT);
    assert_eq!(selected(&app), ["a.rs", "src"]);
    select_typed(&mut app, '-', "*");
    assert!(selected(&app).is_empty());
}

#[test]
fn the_parent_is_never_selected() {
    let (temp, _) = app_with(&[], &["sub"]);
    std::fs::write(temp.path().join("sub").join("a.rs"), "x").unwrap();
    let mut app = App::new(
        &temp.path().join("sub"),
        100,
        30,
        &crate::settings::Settings::default(),
    );
    for panel in &mut app.panels {
        panel.options.select_folders = true;
    }
    gray(&mut app, '*', KeyModifiers::CONTROL);
    gray(&mut app, '+', KeyModifiers::SHIFT);
    select_typed(&mut app, '+', "*");
    assert_eq!(selected(&app), ["a.rs"]);
}
