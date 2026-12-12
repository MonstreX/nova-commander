//! The daily check for a newer release (ADR-0036) and an update's end told once the screen is free.

use super::*;

#[test]
fn the_daily_check_is_due_once_a_day() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("settings").join("update-check");
    assert!(due(&file, 20_000), "never checked");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "20000");
    assert!(!due(&file, 20_000), "not again that day");
    assert!(due(&file, 20_001), "the next day");
    assert!(due(&file, 19_999), "a clock put back");
    std::fs::write(&file, "nonsense").unwrap();
    assert!(due(&file, 20_001), "a file that says no day");
}

/// The app with the daily check started (`daily` the setting) against a server listing `tag`, its
/// day file in its folder; ticked until it offers or a while has gone.
fn daily(on: bool, tag: &str, dialog_up: bool) -> (tempfile::TempDir, App) {
    let address = serve(vec![("/releases".to_string(), plain_list(tag))]);
    TEST_RELEASES.with(|url| *url.borrow_mut() = format!("{address}/releases"));
    let temp = tempfile::tempdir().unwrap();
    own_program(&temp);
    let settings = Settings {
        check_updates_daily: on,
        ..Settings::default()
    };
    let mut app = App::new(temp.path(), 100, 40, &settings);
    if dialog_up {
        app.show_dialog(Dialog::message("Other", vec!["up".to_string()]));
    }
    app.start_daily_update_check(&temp.path().join("update-check"));
    let most = if dialog_up { 1 } else { 5 };
    pumped(&mut app, std::time::Duration::from_secs(most));
    (temp, app)
}

/// The loop's update step run until it tells something (true) or the check has ended or `most` gone.
fn pumped(app: &mut App, most: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + most;
    while std::time::Instant::now() < deadline {
        if app.pump_updates() {
            return true;
        }
        if app.work.daily_update.is_none() && app.work.updated.is_none() {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

#[test]
fn the_daily_check_offers_a_newer_release_at_start_with_cancel_focused() {
    let (temp, app) = daily(true, "v99.0.0", false);
    let (_, lines, buttons, _) = shown(&app);
    assert!(lines[0].contains("99.0.0 is available"), "{lines:?}");
    assert_eq!(buttons, ["Update", "&Open the page", "Cancel"]);
    assert!(
        matches!(&app.overlay, Some(Overlay::Dialog(Dialog::Form { form, .. })) if form.focus == form.items.len() - 1),
        "Cancel focused"
    );
    assert!(temp.path().join("update-check").exists());
}

#[test]
fn an_update_s_end_after_esc_is_told_once_the_screen_is_free() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path(), 100, 40, &Settings::default());
    let (sender, outcome) = mpsc::channel();
    app.work.updated = Some(outcome);
    app.show_dialog(Dialog::message("Stopped", vec!["Esc's notice".to_string()]));
    let release = Release {
        version: semver::Version::new(99, 0, 0),
        notes: String::new(),
        published: None,
        package: update::release::Asset {
            name: String::new(),
            size: 0,
            url: String::new(),
            sha256: None,
        },
    };
    sender.send((Ok(()), release)).unwrap();
    assert!(!app.pump_updates(), "the notice in front kept");
    app.handle_key(ENTER);
    assert!(app.pump_updates());
    let (_, lines, buttons, _) = shown(&app);
    assert_eq!(lines[0], "Nova Commander 99.0.0 is installed.");
    assert_eq!(buttons, ["Exit now", "Later"]);
}

#[test]
fn the_daily_check_tells_nothing_when_off_or_newest() {
    let (temp, app) = daily(false, "v99.0.0", false);
    assert!(app.overlay.is_none(), "off: no check");
    assert!(!temp.path().join("update-check").exists());
    let (_temp, app) = daily(true, "v0.0.1", false);
    assert!(app.overlay.is_none(), "the newest: nothing told");
}

#[test]
fn the_daily_check_waits_for_the_dialog_in_front() {
    let (_temp, mut app) = daily(true, "v99.0.0", true);
    let (title, ..) = shown(&app);
    assert_eq!(title, "Other", "the dialog in front kept");
    app.handle_key(ENTER);
    assert!(pumped(&mut app, std::time::Duration::from_secs(5)));
    let (_, lines, ..) = shown(&app);
    assert!(lines[0].contains("99.0.0 is available"), "{lines:?}");
}
