//! The back shell with a real bash (Unix only): lines run in their folders one after another, what a
//! line sets stays for the next, the folder a line ends in comes back, Ctrl+C and `exit` end a line.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::BackShell;
use crate::terminal::pty::Pty;

fn open() -> (Pty, BackShell) {
    let (pty, slave) = Pty::open(24, 100).expect("a pseudo terminal");
    (pty, BackShell::for_tests(slave))
}

/// Pumps until `done` or 20 s have passed.
fn drive(pty: &mut Pty, shell: &mut BackShell, done: impl Fn(&BackShell) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        shell
            .pump_waiting(pty, Duration::from_millis(50))
            .expect("pumped");
        if done(shell) {
            return true;
        }
    }
    false
}

fn run(pty: &mut Pty, shell: &mut BackShell, dir: &Path, line: &str) {
    let shown = format!(
        "{}{line}",
        crate::terminal::Order::shown(dir, line).prompt_text()
    );
    shell.run(pty, dir, line, &shown);
    assert!(
        drive(pty, shell, |shell| !shell.has_command()),
        "`{line}` ends: {}",
        text(pty)
    );
}

fn text(pty: &Pty) -> String {
    pty.screen().contents()
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().expect("there")
}

/// Review of the Linux implementation E7: the tests' shell keeps no history (and, started with
/// `--norc --noprofile`, reads none of the user's rc files).
#[test]
fn the_tests_shell_keeps_no_history() {
    let temp = tempfile::tempdir().unwrap();
    let (mut pty, mut shell) = open();
    run(&mut pty, &mut shell, temp.path(), "echo hist-[$HISTFILE]");
    assert!(text(&pty).contains("hist-[/dev/null]"), "{}", text(&pty));
}

#[test]
fn a_line_runs_in_its_folder_after_its_prompt_line() {
    let temp = tempfile::tempdir().unwrap();
    let (mut pty, mut shell) = open();
    run(&mut pty, &mut shell, temp.path(), "echo sum-$((40+2)); pwd");
    let shown = text(&pty);
    let mark = crate::platform::process::prompt_mark();
    let prompt = format!("{}{mark}echo sum-$((40+2)); pwd", temp.path().display());
    assert!(shown.contains(&prompt), "the prompt line: {shown}");
    assert!(shown.contains("sum-42"), "the shell's own syntax: {shown}");
    assert!(shown.contains(&temp.path().display().to_string()));
    assert!(!shown.contains("_nc_"), "no mark shows: {shown}");
    assert!(
        !shown.contains("NCRESULT"),
        "the typed line is hidden: {shown}"
    );
}

#[test]
fn what_a_line_sets_stays_for_the_next() {
    let temp = tempfile::tempdir().unwrap();
    let (mut pty, mut shell) = open();
    run(
        &mut pty,
        &mut shell,
        temp.path(),
        "kept=forty-two; alias say=echo",
    );
    run(&mut pty, &mut shell, temp.path(), "say got-$kept");
    assert!(text(&pty).contains("got-forty-two"), "{}", text(&pty));
}

#[test]
fn the_folder_a_line_ends_in_comes_back_and_a_failure_leaves_none() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("sub")).unwrap();
    let (mut pty, mut shell) = open();
    run(&mut pty, &mut shell, temp.path(), "cd sub");
    let folder = shell.take_folder().expect("a folder");
    assert_eq!(canonical(&folder), canonical(&temp.path().join("sub")));
    run(&mut pty, &mut shell, temp.path(), "cd nowhere");
    assert!(shell.take_folder().is_none(), "the line failed");
}

#[test]
fn ctrl_c_stops_a_line_and_the_next_one_runs() {
    let temp = tempfile::tempdir().unwrap();
    let (mut pty, mut shell) = open();
    shell.run(&mut pty, temp.path(), "sleep 30", "sleep 30");
    assert!(drive(&mut pty, &mut shell, |shell| matches!(
        shell.state,
        super::State::Running(_)
    )));
    std::thread::sleep(Duration::from_millis(200));
    pty.send(&[3]).unwrap();
    assert!(
        drive(&mut pty, &mut shell, |shell| !shell.has_command()),
        "stopped: {}",
        text(&pty)
    );
    run(&mut pty, &mut shell, temp.path(), "echo after-it");
    assert!(text(&pty).contains("after-it"));
}

#[test]
fn a_shell_ended_by_exit_starts_again_with_the_next_line() {
    let temp = tempfile::tempdir().unwrap();
    let (mut pty, mut shell) = open();
    run(&mut pty, &mut shell, temp.path(), "exit");
    run(&mut pty, &mut shell, temp.path(), "echo again-here");
    assert!(text(&pty).contains("again-here"), "{}", text(&pty));
}

/// Review of the Linux implementation B7: the scripts' folder is made new, its user's only, and goes
/// with the shell; none is made before a line.
#[test]
fn the_scripts_folder_is_the_users_only_and_goes_with_the_shell() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let (mut pty, mut shell) = open();
    assert!(shell.scripts.is_none());
    run(&mut pty, &mut shell, temp.path(), "echo made");
    let folder = shell.scripts.clone().expect("made with the line");
    let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    drop(shell);
    assert!(!folder.exists(), "gone with the shell");
}

/// Review of the Linux implementation A5: a name's byte that is no UTF-8, escaped in the line as the
/// panels show it, reaches the shell as that byte; the folder a line ends in keeps its bytes too.
#[test]
fn a_name_s_bytes_reach_the_shell_as_they_are() {
    use std::os::unix::ffi::OsStrExt;
    let temp = tempfile::tempdir().unwrap();
    let odd = temp.path().join(std::ffi::OsStr::from_bytes(b"d\xFF"));
    std::fs::create_dir(&odd).unwrap();
    let (mut pty, mut shell) = open();
    run(
        &mut pty,
        &mut shell,
        temp.path(),
        "touch made-\u{E5CA}fe && cd d\u{E5CA}ff",
    );
    assert!(
        temp.path()
            .join(std::ffi::OsStr::from_bytes(b"made-\xFE"))
            .exists()
    );
    assert_eq!(
        shell.folder.as_deref().map(canonical),
        Some(canonical(&odd))
    );
}
