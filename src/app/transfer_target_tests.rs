//! The F5 / F6 target as FAR reads it, from the keys to the disk: `newdir\` makes the folder, the folders
//! missing before a new name are made, several items for a name that is not there ask FAR's "Does it
//! specify a folder name or file name?".

use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use super::App;
use super::Overlay;
use super::dialog::{ConfirmAction, Dialog};
use super::transfer_mask_tests::{app_on, names, press, shown, type_and_go};

fn finish(app: &mut App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.tasks.active() > 0 || app.shown_task.is_some() || app.is_waiting() {
        assert!(
            std::time::Instant::now() < deadline,
            "the operation did not end"
        );
        app.tick();
    }
}

/// Two files selected in a folder of their own.
fn two_files() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("a.txt"), "a").unwrap();
    std::fs::write(temp.path().join("b.txt"), "b").unwrap();
    let mut app = app_on(temp.path(), 3);
    super::fileops::tests::select_all_files(&mut app);
    (temp, app)
}

/// The question shown, its lines.
fn question(app: &App) -> Vec<String> {
    match &app.overlay {
        Some(Overlay::Dialog(Dialog::Confirm {
            lines,
            buttons,
            action: ConfirmAction::FolderOrFile(..),
            ..
        })) => {
            assert_eq!(buttons, &["Folder", "File", "Cancel"]);
            lines.clone()
        }
        _ => panic!("no \"folder or file\" question: {:?}", shown(app)),
    }
}

/// `newdir\` for one file: FAR makes the folder and copies into it (a file `newdir` before).
#[test]
fn a_target_ending_with_a_separator_is_a_folder_made_for_the_file() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("a.txt"), "a").unwrap();
    let mut app = app_on(temp.path(), 2);
    app.panels[0].go_to_name("a.txt");
    let typed = format!("newdir{}", std::path::MAIN_SEPARATOR);
    type_and_go(&mut app, KeyCode::F(5), KeyModifiers::NONE, &typed);
    assert_eq!(shown(&app), None);
    assert_eq!(names(&temp.path().join("newdir")), ["a.txt"]);
}

/// `sub\deeper\x.txt`: the folders made, the file under its new name (an error before).
#[test]
fn the_folders_missing_before_a_typed_name_are_made() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("a.txt"), "a").unwrap();
    let mut app = app_on(temp.path(), 2);
    app.panels[0].go_to_name("a.txt");
    let typed = ["sub", "deeper", "x.txt"].join(std::path::MAIN_SEPARATOR_STR);
    type_and_go(&mut app, KeyCode::F(6), KeyModifiers::NONE, &typed);
    assert_eq!(shown(&app), None);
    assert_eq!(names(&temp.path().join("sub").join("deeper")), ["x.txt"]);
    assert_eq!(names(temp.path()), ["sub"], "moved");
}

/// Several items for a name not there: FAR's question; Folder makes it and copies them in.
#[test]
fn several_items_for_a_missing_name_ask_and_folder_copies_them_into_it() {
    let (temp, mut app) = two_files();
    type_and_go(&mut app, KeyCode::F(5), KeyModifiers::NONE, "together");
    let lines = question(&app);
    assert!(lines[0].ends_with("together"), "{lines:?}");
    assert_eq!(lines[1], "Does it specify a folder name or file name?");
    press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    finish(&mut app);
    assert_eq!(names(&temp.path().join("together")), ["a.txt", "b.txt"]);
}

/// File writes each under the name (the second asked about the first); Cancel does nothing.
#[test]
fn file_writes_each_under_the_name_and_cancel_does_nothing() {
    let (temp, mut app) = two_files();
    type_and_go(&mut app, KeyCode::F(5), KeyModifiers::NONE, "nothing");
    question(&app);
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    finish(&mut app);
    assert_eq!(names(temp.path()), ["a.txt", "b.txt"], "Cancel");

    type_and_go(&mut app, KeyCode::F(5), KeyModifiers::NONE, "one");
    question(&app);
    press(&mut app, KeyCode::Right, KeyModifiers::NONE);
    press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !temp.path().join("one").is_file() || app.is_waiting() {
        assert!(std::time::Instant::now() < deadline, "no copy");
        app.tick();
    }
    assert!(temp.path().join("one").is_file(), "a file, not a folder");
}

/// FAR's `os::env::expand` of the target (`%NAME%`, far2l's `$NAME`); the other panel's folder as
/// offered is left as it is, a `%` in its name too.
#[test]
fn a_variable_in_the_target_is_expanded_but_not_in_the_other_panel_s_folder() {
    let temp = tempfile::tempdir().unwrap();
    let percent = temp.path().join("100%x%");
    std::fs::create_dir(&percent).unwrap();
    std::fs::write(temp.path().join("a.txt"), "a").unwrap();
    let mut app = app_on(temp.path(), 3);
    app.terminal.environment.set("NC_TEST_TARGET", "named");
    app.terminal.environment.set("x", "WRONG");
    app.panels[0].go_to_name("a.txt");
    let typed = if cfg!(windows) {
        "%NC_TEST_TARGET%.txt"
    } else {
        "$NC_TEST_TARGET.txt"
    };
    type_and_go(&mut app, KeyCode::F(5), KeyModifiers::NONE, typed);
    assert!(temp.path().join("named.txt").is_file());
    app.panels[1].path = crate::vfs::VfsPath::local(&percent);
    app.panels[0].go_to_name("a.txt");
    let offered = percent.display().to_string();
    type_and_go(&mut app, KeyCode::F(5), KeyModifiers::NONE, &offered);
    assert_eq!(names(&percent), ["a.txt"]);
}

/// FAR's copy to `nul` (Unix: `/dev/null`): F5 and F6 of a folder read it all and leave it as it was;
/// no file `nul` is made, no error, nothing moved.
#[test]
fn f5_and_f6_into_nul_read_everything_and_change_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("folder");
    std::fs::create_dir_all(folder.join("inner")).unwrap();
    std::fs::write(folder.join("inner").join("a.txt"), "a").unwrap();
    let mut app = app_on(temp.path(), 2);
    let typed = if cfg!(windows) { "nul" } else { "/dev/null" };
    for key in [KeyCode::F(5), KeyCode::F(6)] {
        app.panels[0].go_to_name("folder");
        type_and_go(&mut app, key, KeyModifiers::NONE, typed);
        assert_eq!(shown(&app), None, "{key:?}");
        assert_eq!(names(temp.path()), ["folder"], "{key:?}");
        assert_eq!(names(&folder.join("inner")), ["a.txt"], "{key:?}");
    }
}

/// A name that is there, a mask or a `\` typed: no question.
#[test]
fn an_existing_folder_a_mask_or_a_separator_ask_nothing() {
    let (temp, mut app) = two_files();
    std::fs::create_dir(temp.path().join("there")).unwrap();
    let slash = format!("made{}", std::path::MAIN_SEPARATOR);
    for typed in ["there", "*.bak", slash.as_str()] {
        // The copy took the marks off: the two files again, by name.
        let panel = app.active_panel_mut();
        panel.selected.clear();
        panel
            .selected
            .extend(["a.txt".to_string(), "b.txt".to_string()]);
        type_and_go(&mut app, KeyCode::F(5), KeyModifiers::NONE, typed);
        assert_eq!(shown(&app), None, "{typed}");
    }
    assert_eq!(names(&temp.path().join("there")), ["a.txt", "b.txt"]);
    assert_eq!(names(&temp.path().join("made")), ["a.txt", "b.txt"]);
    assert!(temp.path().join("a.bak").is_file());
}
