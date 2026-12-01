//! A start without a terminal (a desktop's launcher, a file manager's double click): the program draws
//! in a terminal and has none, so it starts itself again in one of the system's terminal emulators, as
//! Windows' `reopen_in_plain_console` starts it again in a console. far2l opens its own graphical
//! window then (`far2l.desktop`, `--notty`); this program has none, so a terminal is its window. With
//! no terminal emulator to be found the user is told so on the desktop rather than nothing showing.

use std::ffi::OsString;
use std::fs::File;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The argument the program started again is given, so it never starts itself once more.
const IN_TERMINAL: &str = "--in-terminal";

/// How long a terminal emulator is watched for failing at once (no display it can open, a broken
/// one): one still running then, or gone with success (`gnome-terminal` hands the window to its
/// server), is taken to show the program.
const FAILS_WITHIN: Duration = Duration::from_millis(1500);

/// The terminal emulators tried after the user's `$TERMINAL`, each with how it is told the program
/// to run: Debian's chosen one first (its `-e` takes the program and its arguments by policy), then
/// the desktops' own, then the ones every system has.
const EMULATORS: &[(&str, &[&str])] = &[
    ("x-terminal-emulator", &["-e"]),
    ("gnome-terminal", &["--"]),
    ("konsole", &["-e"]),
    ("xfce4-terminal", &["-x"]),
    ("mate-terminal", &["-x"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("foot", &[]),
    ("wezterm", &["start", "--"]),
    ("xterm", &["-e"]),
];

/// The programs that may tell the user no terminal emulator was found, each with its arguments
/// before the text.
const NOTIFIERS: &[(&str, &[&str])] = &[
    ("notify-send", &["--urgency=critical", "Nova Commander"]),
    ("zenity", &["--error", "--title=Nova Commander", "--text"]),
    ("kdialog", &["--title", "Nova Commander", "--error"]),
    ("xmessage", &["-center"]),
];

const NO_EMULATOR: &str = "Nova Commander runs in a terminal, and no terminal emulator was found \
     (x-terminal-emulator, gnome-terminal, konsole, xfce4-terminal, xterm...). Install one, or set \
     TERMINAL to yours.";

/// Started without a terminal on a desktop: the program started again in a terminal emulator, or the
/// user told none was found; true then, and the caller ends. False when the program has a terminal,
/// has no desktop to open one on, or is the one started again.
pub fn reopen_in_plain_console() -> bool {
    let given: Vec<OsString> = std::env::args_os().skip(1).collect();
    if given.iter().any(|argument| argument == IN_TERMINAL)
        || File::open("/dev/tty").is_ok()
        || !on_a_desktop()
    {
        return false;
    }
    let Ok(program) = std::env::current_exe() else {
        return false;
    };
    let mut program_line = vec![program.into_os_string(), IN_TERMINAL.into()];
    program_line.extend(given);
    let opened = candidates(std::env::var("TERMINAL").ok().as_deref())
        .into_iter()
        .any(|emulator| shows(&emulator, &program_line));
    if !opened {
        tell_no_emulator();
    }
    true
}

/// A graphical session to open a window in: X's or Wayland's.
fn on_a_desktop() -> bool {
    ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// The terminal emulators in the order they are tried, each as its program and the arguments before
/// the program it runs: the user's `$TERMINAL` first (its words, then `-e`, as the window managers'
/// `sensible-terminal` scripts give it), then [`EMULATORS`].
fn candidates(user: Option<&str>) -> Vec<Vec<String>> {
    let mut list = Vec::new();
    if let Some(user) = user {
        let mut words: Vec<String> = user.split_whitespace().map(String::from).collect();
        if !words.is_empty() {
            words.push("-e".into());
            list.push(words);
        }
    }
    for (name, arguments) in EMULATORS {
        let mut words = vec![(*name).to_string()];
        words.extend(arguments.iter().map(|argument| (*argument).to_string()));
        list.push(words);
    }
    list
}

/// Whether `emulator` started and did not fail at once.
fn shows(emulator: &[String], program_line: &[OsString]) -> bool {
    let Some((name, arguments)) = emulator.split_first() else {
        return false;
    };
    let started = Command::new(name)
        .args(arguments)
        .args(program_line)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    started.is_ok_and(not_failed_at_once)
}

fn not_failed_at_once(mut child: Child) -> bool {
    let watched = Instant::now();
    while watched.elapsed() < FAILS_WITHIN {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return false,
        }
    }
    true
}

/// The first of [`NOTIFIERS`] that starts tells the user no terminal emulator was found.
fn tell_no_emulator() {
    for (name, arguments) in NOTIFIERS {
        let started = Command::new(name)
            .args(*arguments)
            .arg(NO_EMULATOR)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if started.is_ok() {
            return;
        }
    }
}

#[cfg(test)]
#[path = "terminal_start_tests.rs"]
mod tests;
