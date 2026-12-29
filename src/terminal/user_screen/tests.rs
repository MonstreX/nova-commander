//! The user screen: lines one after another, in their folders, where FAR puts them.

use std::path::Path;

use super::*;
#[cfg(windows)]
use crate::platform::input::key;
use std::time::{Duration, Instant};

/// Feeds output until `done` or 20 s have passed (blocking receive, no sleeping).
fn drive(screen: &mut UserScreen, done: impl Fn(&UserScreen) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        screen.pump_waiting(Duration::from_millis(50)).unwrap();
        if done(screen) {
            return true;
        }
    }
    false
}

impl UserScreen {
    fn run(&mut self, dir: &Path, line: &str, environment: &Environment) -> io::Result<()> {
        self.give(Order::line(dir, line), environment)
    }

    #[cfg(windows)]
    fn run_file(&mut self, dir: &Path, path: &Path, environment: &Environment) -> io::Result<()> {
        self.give(Order::file(dir, path), environment)
    }

    #[cfg(windows)]
    fn show(&mut self, dir: &Path, line: &str) -> io::Result<()> {
        self.give(Order::shown(dir, line), &Environment::default())
    }

    /// Whether anything runs or waits, a list the program shows too.
    #[cfg(windows)]
    fn is_busy(&self) -> bool {
        matches!(&self.engine, Engine::Runners(_, runners) if runners.is_busy())
    }
}

fn text(screen: &UserScreen) -> String {
    screen.text()
}

/// The runners' engine with cmd (Windows'); Linux's back shell has back_shell/tests.rs.
#[cfg(windows)]
#[test]
fn commands_run_one_after_another_in_their_folders() {
    let temp = tempfile::tempdir().unwrap();
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    std::fs::create_dir(&first).unwrap();
    std::fs::create_dir(&second).unwrap();
    std::fs::write(first.join("marker-one.txt"), "").unwrap();
    std::fs::write(second.join("marker-two.txt"), "").unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();
    let environment = Environment::default();

    screen.run(&first, "dir /b", &environment).unwrap();
    screen.run(&second, "dir /b", &environment).unwrap();
    assert!(screen.has_command());

    assert!(drive(&mut screen, |screen| !screen.has_command()
        && text(screen).contains("marker-two.txt")));
    let shown = text(&screen);
    let one = shown.find(&format!("{}>dir /b", first.display())).unwrap();
    let two = shown.find(&format!("{}>dir /b", second.display())).unwrap();
    assert!(one < shown.find("marker-one.txt").unwrap());
    assert!(shown.find("marker-one.txt").unwrap() < two);
    assert!(!shown[two..].contains("marker-one.txt"));
}

/// The owner's friend: a command's output starts by the command line, the key bar's row under it,
/// as in FAR - not at the top of the screen.
#[cfg(windows)]
#[test]
fn a_command_starts_at_the_bottom_above_the_key_bar() {
    let temp = tempfile::tempdir().unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();
    screen.set_gap(1);

    screen
        .run(temp.path(), "echo at-the-bottom", &Environment::default())
        .unwrap();

    let shown = drive(&mut screen, |screen| {
        !screen.has_command() && text(screen).contains("\nat-the-bottom")
    });
    assert!(shown, "{}", text(&screen));
    let places = |screen: &UserScreen| {
        let shown = text(screen);
        let mut rows = shown.lines();
        let prompt = rows.position(|row| row.ends_with(">echo at-the-bottom"));
        let output = shown.lines().position(|row| row == "at-the-bottom");
        (prompt, output)
    };
    // FAR's `console_session`: an empty row, the command line's and the key bar's under it. The pseudo
    // console sends its last picture after the runner has ended.
    let expected = (Some(25), Some(26));
    drive(&mut screen, |screen| places(screen) == expected);
    assert_eq!(places(&screen), expected, "{}", text(&screen));
}

#[test]
fn no_process_is_left_in_the_folder_after_a_command() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("busy");
    std::fs::create_dir(&folder).unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();

    screen
        .run(&folder, "echo done-in-busy", &Environment::default())
        .unwrap();
    assert!(drive(&mut screen, |screen| !screen.has_command()));

    // A shell sitting in the folder made this fail with "access denied" (os error 5).
    super::super::rename_soon(&folder, &temp.path().join("moved")).unwrap();
}

/// The runners' engine with cmd (Windows'); Linux's back shell has back_shell/tests.rs.
#[cfg(windows)]
#[test]
fn a_shown_line_runs_nothing_and_quotes_reach_the_interpreter_intact() {
    let temp = tempfile::tempdir().unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();

    screen.show(temp.path(), "cd \"far away\"").unwrap();
    assert!(!screen.has_command());
    screen
        .run(
            temp.path(),
            "echo \"a b\" & echo second-part",
            &Environment::default(),
        )
        .unwrap();

    assert!(drive(&mut screen, |screen| text(screen)
        .contains("second-part")
        && !screen.has_command()));
    let shown = text(&screen);
    assert!(shown.contains(&format!("{}>cd \"far away\"", temp.path().display())));
    assert!(shown.contains("\n\"a b\" \n") || shown.contains("\n\"a b\"\n"));
}

/// The runners' engine with cmd (Windows'); Linux's back shell has back_shell/tests.rs.
#[cfg(windows)]
#[test]
fn environment_changes_reach_the_command() {
    let temp = tempfile::tempdir().unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();
    let mut environment = Environment::default();
    environment.set("NC_SCREEN_TEST", "value-77");
    environment.set("NC_SCREEN_GONE", "x");
    environment.set("NC_SCREEN_GONE", "");

    screen
        .run(
            temp.path(),
            "echo [%NC_SCREEN_TEST%] [%NC_SCREEN_GONE%]",
            &environment,
        )
        .unwrap();

    assert!(drive(&mut screen, |screen| text(screen)
        .contains("[value-77] [%NC_SCREEN_GONE%]")));
}

/// The runners' engine with cmd (Windows'); Linux's back shell has back_shell/tests.rs.
#[cfg(windows)]
#[test]
fn ctrl_c_stops_a_command_and_the_next_one_runs() {
    let temp = tempfile::tempdir().unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();
    let environment = Environment::default();
    screen
        .run(temp.path(), "ping -t 127.0.0.1", &environment)
        .unwrap();
    assert!(drive(&mut screen, |screen| text(screen).contains("127.0.0.1:")));

    screen.send(b"\x03").unwrap();
    assert!(drive(&mut screen, |screen| !screen.has_command()));
    screen
        .run(temp.path(), "echo after-ctrl-c", &environment)
        .unwrap();

    assert!(drive(&mut screen, |screen| !screen.has_command()
        && text(screen).contains("\nafter-ctrl-c")));
    // The prompt line starts a line of its own after `^C`.
    let prompt = format!("{}>echo after-ctrl-c", temp.path().display());
    assert!(text(&screen).lines().any(|line| line == prompt));
}

/// The runners' engine with cmd (Windows'); Linux's back shell has back_shell/tests.rs.
#[cfg(windows)]
#[test]
fn nothing_runs_in_a_folder_that_is_gone() {
    let temp = tempfile::tempdir().unwrap();
    let gone = temp.path().join("gone");
    let mut screen = UserScreen::new(30, 120).unwrap();

    // The line on screen is not its output: only running it expands `%...%`.
    screen
        .run(
            &gone,
            "echo ran-%USERNAME:~0,0%7b2",
            &Environment::default(),
        )
        .unwrap();

    let prompt = format!("{}>echo ran-", gone.display());
    assert!(drive(&mut screen, |screen| !screen.has_command()
        && text(screen).contains(&prompt)));
    assert!(matches!(
        screen.take_failure(),
        Some((_, ExecuteFailure::CannotExecute { .. }))
    ));
    assert!(!text(&screen).contains("ran-7b2"));
}

/// The runners' engine with cmd (Windows'); Linux's back shell has back_shell/tests.rs.
#[cfg(windows)]
#[test]
fn a_batch_files_name_may_hold_what_the_interpreter_would_take_for_syntax() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("a b&c.cmd");
    std::fs::write(&path, "@echo ran-9c4\r\n").unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();

    screen
        .run_file(temp.path(), &path, &Environment::default())
        .unwrap();

    assert!(drive(&mut screen, |screen| !screen.has_command()
        && text(screen).contains("ran-9c4")));
    assert!(text(&screen).contains(">a b&c.cmd"));
    assert!(screen.take_failure().is_none());
}

/// The runners' engine with cmd (Windows'); Linux's back shell has back_shell/tests.rs.
#[cfg(windows)]
#[test]
fn a_programs_name_means_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("a%PATH%b.exe");
    let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    std::fs::copy(system.join("System32").join("hostname.exe"), &path).unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();

    screen
        .run_file(temp.path(), &path, &Environment::default())
        .unwrap();

    // With the name expanded nothing would start, and that is reported.
    assert!(drive(&mut screen, |screen| !screen.has_command()
        && text(screen).contains(">a%PATH%b.exe")));
    assert!(screen.take_failure().is_none());
}

#[test]
fn a_program_is_started_without_the_interpreter() {
    let temp = tempfile::tempdir().unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();

    // `%COMSPEC%` itself, told to print a value only the started process can see as its parent's:
    // a program given on the line gets its parameters exactly as typed.
    screen
        .run(
            temp.path(),
            "cmd.exe /d /c echo \"as typed-7d1\"",
            &Environment::default(),
        )
        .unwrap();

    assert!(drive(&mut screen, |screen| !screen.has_command()
        && text(screen).contains("\"as typed-7d1\"")));
}

/// Not a file of an unknown type: Windows would bring up its "Open with" window for that.
/// The runners' engine with cmd (Windows'); Linux's back shell has back_shell/tests.rs.
#[cfg(windows)]
#[test]
fn a_program_that_cannot_start_is_reported_with_its_line() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("broken.exe"), "not a program").unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();

    screen
        .run(temp.path(), "broken.exe", &Environment::default())
        .unwrap();

    assert!(drive(&mut screen, |screen| !screen.has_command()));
    let (line, failure) = screen.take_failure().unwrap();
    assert_eq!(line, "broken.exe");
    assert!(matches!(
        failure,
        ExecuteFailure::CannotExecute {
            interpreter: false,
            ..
        }
    ));
}

#[test]
fn what_is_not_found_goes_to_the_interpreter() {
    let temp = tempfile::tempdir().unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();

    screen
        .run(temp.path(), "no-such-program-4e1", &Environment::default())
        .unwrap();

    // cmd says so itself, in the system's language: its message names the program.
    assert!(drive(&mut screen, |screen| !screen.has_command()
        && text(screen).matches("no-such-program-4e1").count() >= 2));
    assert!(screen.take_failure().is_none());
}

/// The runners' engine with cmd (Windows'); Linux's back shell has back_shell/tests.rs.
#[cfg(windows)]
#[test]
fn a_gui_program_is_not_waited_for() {
    let temp = tempfile::tempdir().unwrap();
    // A GUI-subsystem program without a window that runs far longer than the test waits for the
    // command's end: until the test asks it to stop (it removes the file then) or 25 s are over.
    std::fs::write(
        temp.path().join("wait.vbs"),
        [
            "Set files = CreateObject(\"Scripting.FileSystemObject\")",
            "For i = 1 To 250",
            "If files.FileExists(\"stop\") Then files.DeleteFile \"stop\" : WScript.Quit",
            "WScript.Sleep 100",
            "Next",
        ]
        .join("\r\n"),
    )
    .unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();

    screen
        .run(temp.path(), "wscript //B wait.vbs", &Environment::default())
        .unwrap();

    assert!(drive(&mut screen, |screen| !screen.has_command()));
    // The script is still running: it stops when asked and leaves the folder free.
    let stop = temp.path().join("stop");
    std::fs::write(&stop, "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while stop.exists() && Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert!(
        !stop.exists(),
        "the script did not run on after the command ended"
    );
}

/// The runners' engine, the real session behind it (Windows').
#[cfg(windows)]
#[test]
fn cls_leaves_the_screen_empty() {
    let temp = tempfile::tempdir().unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();
    let environment = Environment::default();
    screen
        .run(temp.path(), "echo before-cls", &environment)
        .unwrap();
    assert!(drive(&mut screen, |screen| !screen.has_command()
        && text(screen).contains("\nbefore-cls")));

    let cls = Order {
        work: Work::Clear,
        ..Order::shown(temp.path(), "cls")
    };
    screen.give(cls, &environment).unwrap();

    let empty = drive(&mut screen, |screen| text(screen).trim().is_empty());
    assert!(empty, "{}", text(&screen));
}

#[cfg(windows)]
#[test]
fn a_line_that_is_not_shown_leaves_only_its_output() {
    let temp = tempfile::tempdir().unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();
    let quiet = Order {
        shown: None,
        ..Order::line(temp.path(), "echo not-shown")
    };

    screen.give(quiet, &Environment::default()).unwrap();

    let shown = drive(&mut screen, |screen| {
        !screen.has_command() && text(screen).contains("not-shown")
    });
    assert!(shown, "{}", text(&screen));
    assert!(!text(&screen).contains('>'), "{}", text(&screen));
}

/// A list longer than the screen waits for a key, and Esc stops it.
#[cfg(windows)]
#[test]
fn a_long_list_waits_for_a_key_and_esc_stops_it() {
    let temp = tempfile::tempdir().unwrap();
    let mut screen = UserScreen::new(30, 120).unwrap();
    screen.set_gap(1);
    let list = Order {
        work: Work::List((0..100).map(|n| format!("variable-{n}=x")).collect()),
        ..Order::shown(temp.path(), "set")
    };
    screen.give(list, &Environment::default()).unwrap();

    // 30 rows, the first line under its prompt, two rows kept for what comes back.
    let full = drive(&mut screen, |screen| text(screen).contains("variable-26=x"));
    assert!(full, "{}", text(&screen));
    assert!(!text(&screen).contains("variable-27=x"));
    let escape = u8::try_from(key::ESCAPE).unwrap();
    screen.send(&[escape]).unwrap();
    assert!(drive(&mut screen, |screen| !screen.is_busy()));
    assert!(
        !text(&screen).contains("variable-27=x"),
        "{}",
        text(&screen)
    );
}
