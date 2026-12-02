use super::*;
use crate::app::command::Command;
use crate::app::overlay::Overlay;
use crate::platform::net::RELEASE_PACKAGE;
use crate::settings::Settings;
use crate::update::package::tests::{tar_gz_of, zip_of};
use crate::update::test_server::serve;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sha2::{Digest, Sha256};

const ENTER: KeyEvent = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);

/// The releases' list with one release `tag` carrying this system's package at `url` with `sum`.
fn list(tag: &str, url: &str, sum: Option<&str>) -> Vec<u8> {
    let package = format!("nova-commander-x{}", RELEASE_PACKAGE.unwrap());
    let release = serde_json::json!([{
        "tag_name": tag,
        "draft": false,
        "body": "## Changes\r\n\r\n- Checksums\r\n- Updates",
        "assets": [{
            "name": package,
            "size": 10,
            "browser_download_url": url,
            "digest": sum.map(|sum| format!("sha256:{sum}")),
        }],
    }]);
    serde_json::to_vec(&release).unwrap()
}

fn plain_list(tag: &str) -> Vec<u8> {
    list(tag, "https://example.com/package", None)
}

/// The app after "Check for updates" against a server answering `/releases` with `body`.
fn checked(body: Option<Vec<u8>>) -> (tempfile::TempDir, App) {
    let routes = body.map(|body| ("/releases".to_string(), body));
    let address = serve(routes.into_iter().collect());
    TEST_RELEASES.with(|url| *url.borrow_mut() = format!("{address}/releases"));
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path(), 100, 40, &Settings::default());
    app.execute(Command::CheckUpdates);
    (temp, app)
}

/// The dialog up: its title, lines and buttons (none for a message), and whether it is an error's.
fn shown(app: &App) -> (String, Vec<String>, Vec<&'static str>, bool) {
    match &app.overlay {
        Some(Overlay::Dialog(Dialog::Message {
            title,
            lines,
            error,
            ..
        })) => (title.clone(), lines.clone(), Vec::new(), *error),
        Some(Overlay::Dialog(Dialog::Confirm {
            title,
            lines,
            buttons,
            ..
        })) => (title.clone(), lines.clone(), buttons.clone(), false),
        Some(Overlay::Dialog(other)) => panic!("not a message: {other:?}"),
        _ => panic!("no dialog"),
    }
}

#[test]
fn a_newer_release_is_told_with_its_notes_and_update_offered() {
    let (_temp, app) = checked(Some(plain_list("v99.0.0")));
    let (title, lines, buttons, error) = shown(&app);
    assert_eq!(title, "Updates");
    assert!(!error);
    let this = update::this_version();
    assert_eq!(
        lines,
        [
            format!("Nova Commander 99.0.0 is available (this one is {this})."),
            String::new(),
            "## Changes".to_string(),
            "- Checksums".to_string(),
            "- Updates".to_string(),
        ]
    );
    assert_eq!(buttons, ["Update", "Cancel"]);
}

#[test]
fn no_newer_release_says_this_is_the_newest() {
    let (_temp, app) = checked(Some(plain_list("v0.0.1")));
    let (_, lines, buttons, error) = shown(&app);
    assert!(!error && buttons.is_empty());
    let this = update::this_version();
    assert_eq!(
        lines,
        [format!("Nova Commander {this} is the newest version.")]
    );
}

#[test]
fn a_server_that_fails_is_told_as_an_error() {
    let (_temp, app) = checked(None);
    let (title, lines, _, error) = shown(&app);
    assert_eq!(title, "Updates");
    assert!(error);
    assert!(lines.concat().contains("404"), "{lines:?}");
}

#[test]
fn update_installs_the_release_then_exit_now_asks_to_quit() {
    let temp = tempfile::tempdir().unwrap();
    // This system's kind of package: Windows' zip, Linux's tar.gz.
    let made = temp.path().join("made");
    let marker = "nova-commander-99.0.0/marker.txt";
    match RELEASE_PACKAGE.unwrap().ends_with(".zip") {
        true => zip_of(&made, &[(marker, "new")]),
        false => tar_gz_of(&made, &[(marker, "new", 0o644)]),
    }
    let bytes = std::fs::read(&made).unwrap();
    let sum: String = (Sha256::digest(&bytes).iter())
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let size = bytes.len() as u64;
    let packages = serve(vec![("/package".to_string(), bytes)]);
    let program = temp.path().join("program");
    std::fs::create_dir_all(&program).unwrap();
    std::fs::write(program.join("marker.txt"), "old").unwrap();
    TEST_PROGRAM.with(|place| *place.borrow_mut() = program.clone());

    // Offered as the check offers it (the check takes `https` packages only; this server's is `http`).
    let release = Release {
        version: semver::Version::new(99, 0, 0),
        notes: String::new(),
        package: update::release::Asset {
            name: format!("nova-commander-99.0.0{}", RELEASE_PACKAGE.unwrap()),
            size,
            url: format!("{packages}/package"),
            sha256: Some(sum),
        },
    };
    let home = tempfile::tempdir().unwrap();
    let mut app = App::new(home.path(), 100, 40, &Settings::default());
    app.offer_update(release, 0);
    let (_, _, buttons, _) = shown(&app);
    assert_eq!(buttons, ["Update", "Cancel"]);
    app.handle_key(ENTER);
    let (_, lines, buttons, error) = shown(&app);
    assert!(!error, "{lines:?}");
    assert_eq!(
        lines,
        [
            "Nova Commander 99.0.0 is installed.",
            "It runs from the program's next start on."
        ]
    );
    assert_eq!(buttons, ["Exit now", "Later"]);
    assert_eq!(
        std::fs::read_to_string(program.join("marker.txt")).unwrap(),
        "new"
    );
    app.handle_key(ENTER);
    let (_, lines, _, _) = shown(&app);
    assert!(lines.concat().contains("quit"), "{lines:?}");
}

#[test]
fn a_package_that_cannot_be_checked_is_not_installed_and_said() {
    let temp = tempfile::tempdir().unwrap();
    let program = temp.path().join("program");
    std::fs::create_dir_all(&program).unwrap();
    TEST_PROGRAM.with(|place| *place.borrow_mut() = program.clone());
    let (_home, mut app) = checked(Some(plain_list("v99.0.0")));
    app.handle_key(ENTER);
    let (_, lines, _, error) = shown(&app);
    assert!(error);
    assert!(lines.concat().contains("checksum"), "{lines:?}");
    assert_eq!(
        std::fs::read_dir(&program).unwrap().count(),
        0,
        "nothing written"
    );
}

#[test]
fn long_notes_are_cut() {
    let notes: String = (1..=20).map(|n| format!("line {n}\n")).collect();
    let release = Release {
        version: semver::Version::new(9, 0, 0),
        notes,
        package: update::release::Asset {
            name: String::new(),
            size: 0,
            url: String::new(),
            sha256: None,
        },
    };
    let lines = release_lines(&release);
    assert_eq!(lines.len(), 2 + NOTES + 1);
    assert_eq!(lines[2 + NOTES - 1], format!("line {NOTES}"));
    assert_eq!(lines.last().unwrap(), "\u{2026}");
}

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
    assert_eq!(buttons, ["Update", "Cancel"]);
    assert!(matches!(
        app.overlay,
        Some(Overlay::Dialog(Dialog::Confirm { focused: 1, .. }))
    ));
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
