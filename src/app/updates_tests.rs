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

/// A sum the list gives (the update is never run with it).
const SOME_SUM: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn plain_list(tag: &str) -> Vec<u8> {
    list(tag, "https://example.com/package", Some(SOME_SUM))
}

/// The program's folder of this test's thread its own `temp` unless the test has named one: the
/// report before the update writes a probe there.
fn own_program(temp: &tempfile::TempDir) {
    TEST_PROGRAM.with(|place| {
        if place.borrow().as_os_str().is_empty() {
            *place.borrow_mut() = temp.path().to_path_buf();
        }
    });
}

/// The app after "Check for updates" against a server answering `/releases` with `body`.
fn checked(body: Option<Vec<u8>>) -> (tempfile::TempDir, App) {
    let routes = body.map(|body| ("/releases".to_string(), body));
    let address = serve(routes.into_iter().collect());
    TEST_RELEASES.with(|url| *url.borrow_mut() = format!("{address}/releases"));
    let temp = tempfile::tempdir().unwrap();
    own_program(&temp);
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
    let (temp, app) = checked(Some(plain_list("v99.0.0")));
    let (title, lines, buttons, error) = shown(&app);
    assert_eq!(title, "Updates");
    assert!(!error);
    let this = update::this_version();
    assert_eq!(
        lines[..6],
        [
            format!("Nova Commander 99.0.0 is available (this one is {this})."),
            String::new(),
            "Changes".to_string(),
            "- Checksums".to_string(),
            "- Updates".to_string(),
            String::new(),
        ]
    );
    let package = format!("nova-commander-x{}", RELEASE_PACKAGE.unwrap());
    assert_eq!(lines[6], "Before the update:");
    assert_eq!(
        lines[7],
        format!("\u{221A} Package for this system: {package} (10 bytes)")
    );
    assert!(
        lines[8].starts_with("\u{221A} Checksum (SHA-256): given"),
        "{lines:?}"
    );
    // The folder's item, wrapped where the temporary folder's path is long: its lines read as one.
    let free = (lines.iter())
        .position(|line| line.starts_with("\u{221A} Free space: "))
        .unwrap();
    let folder_item: Vec<&str> = lines[9..free].iter().map(|line| line.trim()).collect();
    let folder = temp.path().display().to_string();
    assert_eq!(
        folder_item.join(" "),
        format!("\u{221A} The program's folder can be written: {folder}")
    );
    assert!(
        lines[9..].iter().all(|line| line.chars().count() <= WIDTH),
        "{lines:?}"
    );
    assert_eq!(lines.len(), free + 1, "{lines:?}");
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
        [
            format!("Nova Commander {this} is the newest version."),
            String::new(),
            "All releases: https://github.com/MonstreX/nova-commander/releases".to_string(),
        ],
        "this version not listed: no day, no notes"
    );
}

#[test]
fn the_newest_tells_its_day_and_notes() {
    let this = update::this_version();
    let listed = serde_json::json!([{
        "tag_name": format!("v{this}"),
        "draft": false,
        "published_at": "2026-12-04T06:55:00Z",
        "body": "## What's new\r\n\r\n- **Pictures** in pixels\r\n- Updates",
        "assets": [],
    }]);
    let (_temp, app) = checked(Some(serde_json::to_vec(&listed).unwrap()));
    let (_, lines, buttons, error) = shown(&app);
    assert!(!error && buttons.is_empty());
    assert_eq!(
        lines,
        [
            format!("Nova Commander {this} is the newest version."),
            "Released on 2026-12-04.".to_string(),
            String::new(),
            "What's new in it:".to_string(),
            "What's new".to_string(),
            "- Pictures in pixels".to_string(),
            "- Updates".to_string(),
            String::new(),
            "All releases: https://github.com/MonstreX/nova-commander/releases".to_string(),
        ]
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
        published: None,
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
    let unchecked = list("v99.0.0", "https://example.com/package", None);
    let (_home, mut app) = checked(Some(unchecked));
    let (_, lines, buttons, error) = shown(&app);
    assert!(!error && buttons.is_empty(), "the report alone, no Update");
    let at = (lines.iter())
        .position(|line| line.starts_with("\u{D7} Checksum (SHA-256)"))
        .unwrap();
    assert_eq!(
        lines[at..at + 2],
        [
            "\u{D7} Checksum (SHA-256): the release gives none, so the download cannot be",
            "  checked"
        ],
        "wrapped to the dialog, its next line under the text"
    );
    assert_eq!(
        lines.last().unwrap(),
        "The update cannot be installed until the items marked \u{D7} are put right."
    );
    app.handle_key(ENTER);
    assert!(app.overlay.is_none(), "closed, nothing started");
    assert!(app.work.updated.is_none());
    assert_eq!(
        std::fs::read_dir(&program).unwrap().count(),
        0,
        "nothing written"
    );
}

#[test]
fn notes_read_without_markdown_joined_and_wrapped() {
    let notes = "## What's new\n\n- **Pictures** in `real` pixels: the picture\n  is painted over the cells.\n\
                 > **Alpha.** Rough edges.\n\nA paragraph\nthat goes on.\n## Next\nafter a heading";
    assert_eq!(
        paragraphs(notes),
        [
            "## What's new",
            "- **Pictures** in `real` pixels: the picture is painted over the cells.",
            "> **Alpha.** Rough edges.",
            "A paragraph that goes on.",
            "## Next",
            "after a heading",
        ]
    );
    assert_eq!(note_lines("## What's new"), ["What's new"]);
    assert_eq!(note_lines("> **Alpha.** Rough"), ["Alpha. Rough"]);
    assert_eq!(note_lines("* `F8` switches"), ["- F8 switches"]);
    let long = format!("- {}", "word ".repeat(30));
    let lines = note_lines(&long);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("- word"), "{lines:?}");
    assert!(lines[1].starts_with("  word"), "under the item's text");
    assert!(lines.iter().all(|line| line.chars().count() <= WIDTH));
}

#[test]
fn long_notes_are_cut() {
    let notes: String = (1..=20).map(|n| format!("- line {n}\n")).collect();
    let release = Release {
        version: semver::Version::new(9, 0, 0),
        notes,
        published: None,
        package: update::release::Asset {
            name: String::new(),
            size: 0,
            url: String::new(),
            sha256: None,
        },
    };
    let lines = release_lines(&release);
    assert_eq!(lines.len(), 2 + NOTES + 1);
    assert_eq!(lines[2 + NOTES - 1], format!("- line {NOTES}"));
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
