use super::*;
use crate::app::dialog::DialogOutcome;
use crate::app::fileops::tests::{app_in, submit_dialog};

fn shown_form(app: &App) -> &Form {
    match &app.overlay {
        Some(Overlay::Dialog(Dialog::Form {
            form,
            action: FormAction::SudoPassword,
        })) => form,
        _ => panic!("no password dialog"),
    }
}

/// far2l's texts, the password hidden, OK the default.
#[test]
fn the_dialog_is_far2l_s() {
    let form = form("[sudo] password for me: ");
    assert_eq!(form.title, "Operation requires privileges elevation");
    assert!(
        matches!(&form.items[0].control, Control::Label(text) if text == "[sudo] password for me:")
    );
    assert!(matches!(&form.items[1].control, Control::Label(text) if text == PROMPT.text()));
    assert!(form.items[PASSWORD].password);
    assert!(
        matches!(&form.items[OK].control, Control::Button { label, default: true } if label == "OK")
    );
    assert!(form.warning);
}

/// The askpass's question waits for the screen, OK sends the password typed, Cancel none; what was in
/// front comes back each time.
#[test]
fn the_question_goes_to_the_screen_and_the_answer_back() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let asker = app.work.sudo.asker();
    for (typed, button, expected) in [
        ("secret", Some(OK), Some("secret".to_string())),
        ("ignored", None, None),
    ] {
        app.show_dialog(Dialog::message("Under", vec!["kept".to_string()]));
        let asking = Arc::clone(&asker);
        let waiting = std::thread::spawn(move || asking("[sudo] password for me: "));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !app.pump_sudo_password() {
            assert!(
                std::time::Instant::now() < deadline,
                "the question never came"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!app.pump_sudo_password(), "one question at a time");
        let Some(Overlay::Dialog(Dialog::Form { form, .. })) = &mut app.overlay else {
            panic!("no dialog");
        };
        form.set_edit_text(PASSWORD, typed);
        let _ = shown_form(&app);
        match button {
            Some(button) => submit_dialog(&mut app, DialogOutcome::Button(button)),
            None => submit_dialog(&mut app, DialogOutcome::Cancel),
        }
        assert_eq!(waiting.join().unwrap(), expected);
        assert!(
            matches!(&app.overlay, Some(Overlay::Dialog(Dialog::Message { title, .. })) if title == "Under"),
            "what was in front back"
        );
        app.overlay = None;
    }
}

/// A dialog another window took the place of is answered as cancelled, and the next question shows.
#[test]
fn a_dialog_put_away_is_cancelled_and_the_next_one_comes() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let asker = app.work.sudo.asker();
    let ask = |prompt: &'static str| {
        let asking = Arc::clone(&asker);
        std::thread::spawn(move || asking(prompt))
    };
    let first = ask("first");
    while !app.pump_sudo_password() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.sudo_password_in_front());
    app.show_dialog(Dialog::message("Other", vec!["over it".to_string()]));
    assert!(!app.sudo_password_in_front());
    let second = ask("second");
    while !app.pump_sudo_password() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(first.join().unwrap(), None, "the one put away: cancelled");
    assert!(app.sudo_password_in_front(), "the next one shows");
    submit_dialog(&mut app, DialogOutcome::Cancel);
    assert_eq!(second.join().unwrap(), None);
}

/// Review R1v B1: F1 over the password's dialog keeps it waited for; the help closed, OK sends the
/// password typed.
#[test]
fn the_help_over_the_password_keeps_it_waited_for() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let asking = app.work.sudo.asker();
    let waiting = std::thread::spawn(move || asking("[sudo] password for me: "));
    while !app.pump_sudo_password() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.open_help(":Contents");
    assert!(matches!(app.overlay, Some(Overlay::Help(_))));
    assert!(app.sudo_password_in_front(), "seen through the help");
    assert!(!app.pump_sudo_password(), "nothing cancelled");
    let Some(Overlay::Help(window)) = app.overlay.take() else {
        unreachable!()
    };
    app.close_help(*window);
    let Some(Overlay::Dialog(Dialog::Form { form, .. })) = &mut app.overlay else {
        panic!("no dialog back");
    };
    form.set_edit_text(PASSWORD, "secret");
    submit_dialog(&mut app, DialogOutcome::Button(OK));
    assert_eq!(waiting.join().unwrap(), Some("secret".to_string()));
}

/// Work the keys wait for (F7 through the helper) asks the password: the dialog is not under the
/// waiting window and takes the keys typed (review of S7.6k: they were held for after the work).
#[test]
fn work_the_keys_wait_for_leaves_the_password_its_keys() {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let asker = app.work.sudo.asker();
    app.wait_for(Vec::new(), move || {
        let answer = asker("[sudo] password: ").unwrap_or_default();
        Box::new(move |app: &mut App| app.show_dialog(Dialog::message("Got", vec![answer])))
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !app.sudo_password_in_front() {
        assert!(std::time::Instant::now() < deadline, "no question");
        app.tick();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.held_window().is_none(), "not under the waiting window");
    for ch in ['p', 'w'] {
        app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    crate::app::waiting::finish_waiting(&mut app);
    assert!(
        matches!(&app.overlay, Some(Overlay::Dialog(Dialog::Message { lines, .. })) if lines[0] == "pw"),
        "the password typed reached the work"
    );
}
