use super::super::dialog::DialogOutcome;
use super::super::fileops::tests::{
    answers, app_in, finish_transfer, select_all_files, submit_dialog,
};
use super::*;
use std::time::{Duration, Instant};

/// `src/a.txt` ("new") to copy into the folder above, which has an `a.txt` ("old"): the task asks.
fn conflicting_copy() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("src");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("a.txt"), "new").unwrap();
    std::fs::write(temp.path().join("a.txt"), "old").unwrap();
    let mut app = app_in(&source);
    select_all_files(&mut app);
    let sources = app.active_panel().targets();
    app.start_transfer(&sources, &answers(".."), Operation::Copy);
    (temp, app)
}

fn tick_until(app: &mut App, mut done: impl FnMut(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(app) {
        assert!(Instant::now() < deadline, "waited too long");
        app.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn first_status(app: &App) -> Option<Status> {
    app.tasks
        .iter()
        .next()
        .map(crate::jobs::tasks::Task::status)
}

#[test]
fn without_the_copys_confirmation_an_existing_file_is_replaced_unasked() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("src");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("a.txt"), "new").unwrap();
    std::fs::write(temp.path().join("a.txt"), "old").unwrap();
    let mut app = app_in(&source);
    app.prefs.confirm.copy = false;
    select_all_files(&mut app);
    let sources = app.active_panel().targets();
    app.start_transfer(&sources, &answers(".."), Operation::Copy);
    finish_transfer(&mut app);
    assert!(app.overlay.is_none(), "no question about the existing file");
    let replaced = std::fs::read_to_string(temp.path().join("a.txt")).unwrap();
    assert_eq!(replaced, "new");
    assert_eq!(existing_mode(0, false), Existing::Overwrite);
    assert_eq!(existing_mode(0, true), Existing::Ask);
    assert_eq!(existing_mode(2, false), Existing::Skip);
}

#[test]
fn f2_sends_a_task_to_the_background_and_f12_brings_it_and_its_question_back() {
    let (temp, mut app) = conflicting_copy();
    assert!(app.shown_task.is_some());
    assert!(
        !app.status_row_shown(),
        "the operation in front has its dialog; the panels stay where they are"
    );
    app.handle_transfer_key(KeyEvent::from(KeyCode::F(2)));
    assert!(app.shown_task.is_none(), "the panels take keys again");
    tick_until(&mut app, |app| first_status(app) == Some(Status::Waiting));
    assert!(app.overlay.is_none(), "a question in the background waits");
    assert!(app.status_row_shown());

    app.show_screens();
    let Some(Overlay::Dialog(Dialog::List { items, .. })) = &app.overlay else {
        panic!("the Screens list");
    };
    assert!(items[1].contains("Copy question!"), "{items:?}");
    submit_dialog(&mut app, DialogOutcome::Choose(1));
    assert!(app.shown_task.is_some());
    assert!(
        !app.status_row_shown(),
        "back in front, no task is left behind"
    );
    tick_until(&mut app, |app| app.overlay.is_some());
    // "File already exists": its first button, Overwrite.
    submit_dialog(&mut app, DialogOutcome::Button(8));
    finish_transfer(&mut app);

    assert_eq!(
        std::fs::read_to_string(temp.path().join("a.txt")).unwrap(),
        "new"
    );
    assert!(
        app.tasks.is_empty(),
        "seen ending in front, it leaves the list"
    );
    assert!(!app.status_row_shown());
}

#[test]
fn pause_holds_the_task_and_continue_lets_it_go() {
    let (temp, mut app) = conflicting_copy();
    tick_until(&mut app, |app| app.overlay.is_some());
    app.handle_transfer_key(KeyEvent::from(KeyCode::Char('p')));
    assert!(app.tasks.iter().next().is_some_and(|task| task.is_paused()));
    submit_dialog(&mut app, DialogOutcome::Button(8));
    std::thread::sleep(Duration::from_millis(200));
    app.tick();
    assert_eq!(first_status(&app), Some(Status::Paused));
    assert_eq!(
        std::fs::read_to_string(temp.path().join("a.txt")).unwrap(),
        "old"
    );
    app.handle_transfer_key(KeyEvent::from(KeyCode::Char('o')));
    finish_transfer(&mut app);
    assert_eq!(
        std::fs::read_to_string(temp.path().join("a.txt")).unwrap(),
        "new"
    );
}

#[test]
fn quitting_with_a_task_asks_and_cancel_all_quits_once_it_stopped() {
    let (temp, mut app) = conflicting_copy();
    app.handle_transfer_key(KeyEvent::from(KeyCode::F(2)));
    // The task runs and waits for its answer when the user quits.
    tick_until(&mut app, |app| first_status(app) == Some(Status::Waiting));
    app.ask_quit();
    assert!(matches!(
        app.overlay,
        Some(Overlay::Dialog(Dialog::Confirm {
            action: ConfirmAction::QuitWithTasks,
            ..
        }))
    ));
    submit_dialog(&mut app, DialogOutcome::Button(1));
    tick_until(&mut app, App::should_quit);
    assert_eq!(
        std::fs::read_to_string(temp.path().join("a.txt")).unwrap(),
        "old"
    );
}
