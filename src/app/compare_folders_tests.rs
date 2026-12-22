use std::time::{Duration, Instant, SystemTime};

use super::super::fileops::tests::app_in;
use super::super::{App, Command, Dialog, Overlay, Side};

/// Runs the command and waits for its look at the disks to end.
fn compare(app: &mut App) {
    app.execute(Command::CompareFolders);
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.is_waiting() {
        app.tick();
        assert!(Instant::now() < deadline, "never done");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A file written `age_seconds` before one fixed moment: two of one age have one time.
fn write(path: &std::path::Path, text: &str, age_seconds: u64) {
    std::fs::write(path, text).unwrap();
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_767_225_600);
    let time = now - Duration::from_secs(age_seconds);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

/// Two folders side by side: the left one active.
fn two_folders() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    let (left, right) = (temp.path().join("left"), temp.path().join("right"));
    for dir in [&left, &right] {
        std::fs::create_dir(dir).unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
    }
    write(&left.join("same.txt"), "x", 100);
    write(&right.join("same.txt"), "x", 100);
    write(&left.join("newer.txt"), "x", 10);
    write(&right.join("newer.txt"), "x", 100);
    write(&left.join("only.txt"), "x", 100);
    let mut app = app_in(&left);
    app.panels[1] = crate::app::Panel::new(crate::vfs::VfsPath::local(&right));
    (temp, app)
}

fn marked(app: &App, side: Side) -> Vec<String> {
    let panel = &app.panels[side.index()];
    (panel.entries.iter())
        .filter(|entry| panel.selected.contains(&entry.name))
        .map(|entry| entry.name.clone())
        .collect()
}

fn message_lines(app: &App) -> Option<(bool, Vec<String>)> {
    match &app.overlay {
        Some(Overlay::Dialog(Dialog::Message { lines, error, .. })) => {
            Some((*error, lines.clone()))
        }
        _ => None,
    }
}

#[test]
fn the_newer_and_the_lone_files_are_marked() {
    let (_temp, mut app) = two_folders();
    compare(&mut app);
    assert_eq!(marked(&app, Side::Left), ["newer.txt", "only.txt"]);
    assert!(marked(&app, Side::Right).is_empty());
    assert!(app.overlay.is_none(), "something differs: no notice");
}

#[test]
fn the_same_folders_are_told() {
    let (temp, mut app) = two_folders();
    app.panels[1] = crate::app::Panel::new(crate::vfs::VfsPath::local(temp.path().join("left")));
    compare(&mut app);
    let (error, lines) = message_lines(&app).expect("the notice");
    assert!(!error);
    assert_eq!(lines, ["The folders contents seems", "to be identical"]);
}

#[test]
fn another_kind_of_panel_or_a_hidden_one_is_refused() {
    let (_temp, mut app) = two_folders();
    app.execute(Command::InfoPanel(Side::Right));
    compare(&mut app);
    let (error, lines) = message_lines(&app).expect("the warning");
    assert!(error);
    assert_eq!(
        lines,
        [
            "Two file panels are required to perform",
            "the Compare folders command"
        ]
    );
    assert!(marked(&app, Side::Left).is_empty(), "nothing marked");

    let (_temp, mut app) = two_folders();
    app.panels[1].visible = false;
    compare(&mut app);
    assert!(message_lines(&app).is_some_and(|(error, _)| error));
}

#[test]
fn on_the_info_panel_it_does_nothing() {
    let (_temp, mut app) = two_folders();
    app.execute(Command::InfoPanel(Side::Right));
    app.active = Side::Right;
    compare(&mut app);
    assert!(app.overlay.is_none());
    assert!(marked(&app, Side::Left).is_empty());
}

#[test]
fn the_right_panel_active_compares_the_same() {
    let (_temp, mut app) = two_folders();
    app.active = Side::Right;
    compare(&mut app);
    assert_eq!(marked(&app, Side::Left), ["newer.txt", "only.txt"]);
    assert!(marked(&app, Side::Right).is_empty());
}
