//! FAR's Panel settings for the panels' look (U18n): the dialog's switches in FAR's order, and what the
//! ones that change the panels' contents do.

use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::fileops::tests::app_in;
use crate::app::form::Control;
use crate::app::options::OptionsPage;
use crate::app::{App, Command, Dialog, Overlay};
use crate::vfs::VfsPath;

fn app() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("x.b")).unwrap();
    std::fs::create_dir(temp.path().join("y.a")).unwrap();
    let app = app_in(temp.path());
    (temp, app)
}

/// The Panel settings' check boxes, two- and three-state, in the dialog's order.
fn labels(app: &App) -> Vec<String> {
    let Some(Overlay::Dialog(Dialog::Form { form, .. })) = &app.overlay else {
        panic!("no dialog");
    };
    (form.items.iter())
        .filter_map(|item| match &item.control {
            Control::Check { label, .. } | Control::Tristate { label, .. } => Some(label.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_panel_settings_have_far_s_switches_in_far_s_order() {
    let (_temp, mut app) = app();
    app.execute(Command::Options(OptionsPage::Panel));
    let expected = [
        "Show &hidden and system files",
        "Hi&ghlight files",
        "Select &folders",
        "Right clic&k selects files",
        "Sort folder names by e&xtension",
        "Allow re&verse sort modes",
        "&Disable automatic panel update",
        "Network drives autor&efresh",
        "Show &column titles",
        "Show &status line",
        "Show files &total information",
        "Show f&ree size",
        "Show scroll&bar",
        "Show background screens &number",
        "Show sort &mode letter",
        "Show \"&..\" in root folders",
        "Show an arro&w after link names",
    ];
    assert_eq!(labels(&app), expected);
}

#[test]
fn folder_extensions_sort_both_panels_again() {
    let (_temp, mut app) = app();
    let by_extension = crate::vfs::SortOrder::new(crate::vfs::SortMode::Extension);
    app.panels[0].set_sort_order(by_extension);
    let names = |app: &App| -> Vec<String> {
        (app.panels[0].entries.iter())
            .map(|entry| entry.name.clone())
            .collect()
    };
    assert_eq!(names(&app), ["..", "x.b", "y.a"], "whole names by default");
    app.change_layout(|layout| layout.sort_folder_ext = true);
    assert_eq!(names(&app), ["..", "y.a", "x.b"], "FAR's SortFolderExt");
    assert!(app.panels.iter().all(|panel| panel.sort.folder_extensions));
    assert!(app.prefs.layout.sort_folder_ext, "kept to be saved");
}

#[test]
fn dots_in_root_show_a_parent_there_that_goes_up_as_ctrl_pg_up() {
    let (temp, mut app) = app();
    // A folder made after the panel read its own: seen only when the panel reads it again.
    std::fs::create_dir(temp.path().join("z.c")).unwrap();
    let shows_new = |app: &App| {
        app.panels[0]
            .entries
            .iter()
            .any(|entry| entry.name == "z.c")
    };
    app.change_layout(|layout| layout.sort_folder_ext = true);
    assert!(!shows_new(&app), "sorted, not read again");
    app.change_layout(|layout| layout.dots_in_root = true);
    assert!(
        app.panels.iter().all(|panel| panel.layout.dots_in_root),
        "both panels told"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !shows_new(&app) {
        app.tick();
        assert!(Instant::now() < deadline, "the folder was not read again");
        std::thread::sleep(Duration::from_millis(5));
    }
    // The review of U18: at a root without reading it (no real user paths), its ".." given as the
    // reading with "Show \"..\" in root folders" gives it (`jobs::listing`'s test).
    let root = temp.path().ancestors().last().unwrap().to_path_buf();
    app.panels[0].path = VfsPath::local(&root);
    app.panels[0].entries = vec![crate::vfs::Entry::parent()];
    app.panels[0].go_to_name("..");
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(app.panels[0].path, VfsPath::local(&root), "no folder above");
    assert!(
        app.is_waiting() || matches!(app.overlay, Some(Overlay::DriveMenu(_))),
        "FAR's ChangeDir(\"..\") in a root: the drive menu"
    );
}
