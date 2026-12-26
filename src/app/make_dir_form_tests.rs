//! F7's "Make folder": FAR's dialog, its names one or several, the target open with a link type, a
//! junction and a symbolic link made, no name FAR's warning, the choice of several names kept.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::dialog::{DialogOutcome, FormAction};
use crate::app::fileops::tests::{app_in, submit_dialog};
use crate::app::{App, Dialog, Overlay};

fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers));
}

fn form_of(app: &mut App) -> &mut Form {
    match &mut app.overlay {
        Some(Overlay::Dialog(Dialog::Form {
            form,
            action: FormAction::MakeDir(_),
        })) => form,
        _ => panic!("the dialog"),
    }
}

/// F7, `name` typed, the link type `link` with `target`, several names or not, OK; the work done.
fn make(app: &mut App, name: &str, (link, target): (usize, &str), multiple: bool) {
    press(app, KeyCode::F(7), KeyModifiers::NONE);
    let form = form_of(app);
    if let Some(Control::Edit(input)) = form.control_mut(NAME) {
        *input = LineInput::with_text(name);
    }
    if let Some(Control::Edit(input)) = form.control_mut(TARGET) {
        *input = LineInput::with_text(target);
    }
    if let Some(Control::DropDown { chosen, .. }) = form.control_mut(LINK_TYPE) {
        *chosen = link;
    }
    if let Some(Control::Check { checked, .. }) = form.control_mut(MULTIPLE) {
        *checked = multiple;
    }
    submit_dialog(app, DialogOutcome::Button(OK));
}

#[test]
fn the_dialog_is_far_s_and_the_target_opens_with_a_link_type() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    press(&mut app, KeyCode::F(7), KeyModifiers::NONE);
    let form = form_of(&mut app);
    assert_eq!(form.title, "Make folder");
    assert_eq!(form.focus, NAME);
    let history = |form: &Form, at: usize| form.items[at].history.as_ref().unwrap().name.clone();
    assert_eq!(history(form, NAME), "NewFolder");
    assert_eq!(history(form, TARGET), "NewFolderLinkTarget");
    assert!(form.items[TARGET].disabled, "no link: no target");
    assert!(!form.is_checked(MULTIPLE));
    if let Some(Control::DropDown { chosen, .. }) = form.control_mut(LINK_TYPE) {
        *chosen = 1;
    }
    let mut dialog = app.overlay.take().map(|overlay| match overlay {
        Overlay::Dialog(dialog) => dialog,
        _ => panic!("the dialog"),
    });
    follow(dialog.as_mut().unwrap());
    let Some(Dialog::Form { form, .. }) = &dialog else {
        panic!("the form");
    };
    assert!(!form.items[TARGET].disabled, "a junction: its target");
}

/// Review of the Linux implementation D6: far2l's F7 (`mkdir.cpp`) has no link type: its rows hidden,
/// "Process multiple names" where they were, the box 1..8.
#[test]
fn far2l_s_dialog_makes_no_link_on_unix() {
    let form = form(false);
    let links = crate::platform::files::WINDOWS_LINK_KINDS;
    for at in [LINK_TYPE - 1, LINK_TYPE, TARGET - 1, TARGET] {
        assert_eq!(form.items[at].hidden, !links, "item {at}");
    }
    let (row, height) = if links { (7, 12) } else { (5, 10) };
    assert_eq!(form.items[MULTIPLE].y, row);
    assert_eq!(form.height, height);
}

#[test]
fn the_names_one_or_several() {
    assert_eq!(names(r#" "a, b" "#, false), ["a, b"]);
    assert_eq!(names("a;b , c", false), ["a;b , c"]);
    assert_eq!(names(r#"a; "b; c" ,d,, "#, true), ["a", "b; c", "d"]);
    assert!(names(" ; , ", true).is_empty());
    assert!(names("  ", false).is_empty());
}

/// Several names made, the folders on their way too; the cursor on the last name's first folder; the
/// FAR's `DIF_EDITEXPAND` (far2l's too): a variable in the name is its value (`%NAME%`, `$NAME`).
#[test]
fn a_variable_in_the_name_is_expanded() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.terminal.environment.set("NC_TEST_FOLDER", "made");
    let typed = if cfg!(windows) {
        r"%NC_TEST_FOLDER%\deep"
    } else {
        "$NC_TEST_FOLDER/deep"
    };
    make(&mut app, typed, (0, ""), false);
    assert!(temp.path().join("made").join("deep").is_dir());
}

/// choice kept for the next F7 and the settings.
#[test]
fn several_names_are_made_and_the_choice_is_kept() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    make(&mut app, r"one; two\deep, three", (0, ""), true);
    for made in ["one", r"two\deep", "three"] {
        assert!(temp.path().join(made).is_dir(), "{made}");
    }
    let current = app.active_panel().current().map(|entry| entry.name.clone());
    assert_eq!(current.as_deref(), Some("three"));
    assert!(app.prefs.multi_make_dir);
    press(&mut app, KeyCode::F(7), KeyModifiers::NONE);
    assert!(form_of(&mut app).is_checked(MULTIPLE), "kept");
    app.overlay = None;
    make(&mut app, "a;b", (0, ""), false);
    assert!(temp.path().join("a;b").is_dir(), "one name with a `;`");
}

/// No name: FAR's "Incorrect folders list", nothing made.
#[test]
fn no_name_is_far_s_warning() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    make(&mut app, " ;, ", (0, ""), true);
    let Some(Overlay::Dialog(Dialog::Message { title, lines, .. })) = &app.overlay else {
        panic!("the warning");
    };
    assert_eq!(
        (title.as_str(), lines[0].as_str()),
        ("Warning", "Incorrect folders list")
    );
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0);
}

/// A junction and a symbolic link made with their targets (the folders on the way made).
#[cfg(windows)]
#[test]
fn a_junction_and_a_symbolic_link_are_made() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("target");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("in.txt"), "in").unwrap();
    let mut app = app_in(temp.path());
    let quoted = format!("\"{}\"", target.display());
    make(&mut app, r"links\j", (1, &quoted), false);
    let junction = temp.path().join("links").join("j");
    assert!(
        junction
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink()
            || junction.is_dir()
    );
    assert_eq!(
        std::fs::read_to_string(junction.join("in.txt")).unwrap(),
        "in"
    );
    make(&mut app, "s", (2, "target"), false);
    let link = temp.path().join("s");
    match std::fs::read_link(&link) {
        // Symbolic links need the right or developer mode: its error then, nothing left.
        Ok(to) => assert_eq!(to, Path::new("target")),
        Err(_) => assert!(!link.exists()),
    }
}

/// Ticks until the work is done and something is in front; its lines and buttons.
fn failed(app: &mut App) -> (Vec<String>, Vec<String>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.overlay.is_none() || app.is_waiting() {
        assert!(std::time::Instant::now() < deadline, "nothing said");
        app.tick();
    }
    match &app.overlay {
        Some(Overlay::Dialog(Dialog::Confirm { lines, buttons, .. })) => (
            lines.clone(),
            buttons.iter().map(ToString::to_string).collect(),
        ),
        _ => panic!("no question"),
    }
}

fn settled(app: &mut App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.is_waiting() {
        assert!(std::time::Instant::now() < deadline, "never done");
        app.tick();
    }
}

/// U18i: a file where the folder would be: FAR's "Cannot create the folder", the name, why; Retry /
/// Skip / Skip all / Cancel (`retryable_ui_operation`); the file stays.
#[test]
fn a_file_in_the_way_is_far_s_error_with_the_name() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("taken"), "x").unwrap();
    let mut app = app_in(temp.path());
    make(&mut app, "taken", (0, ""), false);
    let (lines, buttons) = failed(&mut app);
    let name = temp.path().join("taken").display().to_string();
    assert_eq!(
        lines,
        [
            "Cannot create the folder",
            name.as_str(),
            "a file with this name exists"
        ]
    );
    assert_eq!(buttons, ["&Retry", "&Skip", "S&kip all", "Cancel"]);
    assert!(temp.path().join("taken").is_file());
    // Retry once the file is gone makes the folder.
    std::fs::remove_file(temp.path().join("taken")).unwrap();
    submit_dialog(&mut app, DialogOutcome::Button(0));
    settled(&mut app);
    assert!(temp.path().join("taken").is_dir());
}

/// Several names: Skip goes on with the ones after the failed one, Skip all passes by every one that
/// fails.
#[test]
fn skip_goes_on_with_the_next_names_and_skip_all_asks_no_more() {
    let temp = tempfile::tempdir().unwrap();
    for name in ["b", "d"] {
        std::fs::write(temp.path().join(name), "x").unwrap();
    }
    let mut app = app_in(temp.path());
    make(&mut app, "a;b;c;d;e", (0, ""), true);
    assert_eq!(failed(&mut app).0[2], "a file with this name exists");
    submit_dialog(&mut app, DialogOutcome::Button(1));
    assert!(failed(&mut app).0[1].ends_with('d'), "c made, d failed");
    submit_dialog(&mut app, DialogOutcome::Button(1));
    settled(&mut app);
    let made: Vec<_> = ["a", "c", "e"]
        .iter()
        .map(|name| temp.path().join(name).is_dir())
        .collect();
    assert_eq!(made, [true, true, true]);

    let temp = tempfile::tempdir().unwrap();
    for name in ["b", "d"] {
        std::fs::write(temp.path().join(name), "x").unwrap();
    }
    let mut app = app_in(temp.path());
    make(&mut app, "a;b;c;d;e", (0, ""), true);
    failed(&mut app);
    submit_dialog(&mut app, DialogOutcome::Button(2));
    settled(&mut app);
    assert!(app.overlay.is_none(), "nothing more asked");
    assert!(temp.path().join("e").is_dir());
}

fn cursor(app: &App) -> String {
    (app.active_panel().current())
        .map(|entry| entry.name.clone())
        .unwrap_or_default()
}

/// The review of U18: FAR's `GoToFile(LastCreatedPath)` after its loop - the cursor on the last name
/// tried, a skipped one too, by Skip as by Skip all.
#[test]
fn the_cursor_ends_on_the_last_name_tried_though_it_failed() {
    for button in [1, 2] {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("b"), "x").unwrap();
        std::fs::write(temp.path().join("c"), "x").unwrap();
        let mut app = app_in(temp.path());
        make(&mut app, "a;b", (0, ""), true);
        failed(&mut app);
        submit_dialog(&mut app, DialogOutcome::Button(button));
        settled(&mut app);
        assert!(temp.path().join("a").is_dir());
        assert_eq!(cursor(&app), "b", "button {button}");
    }
}

/// The review of U18: a link that cannot be made is FAR's "Cannot create the link" (`mkdir.cpp`'s
/// `add_reparse_point`), not the folder's words. Links of this kind are Windows' own.
#[cfg(windows)]
#[test]
fn a_link_that_cannot_be_made_says_so() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("taken"), "x").unwrap();
    let mut app = app_in(temp.path());
    let target = temp.path().display().to_string();
    make(&mut app, "taken", (1, &target), false);
    let (lines, _) = failed(&mut app);
    assert_eq!(lines[0], "Cannot create the link");
    assert!(temp.path().join("taken").is_file());
}
