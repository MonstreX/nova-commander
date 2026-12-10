//! The clipboard's programs (`clip.exe` and PowerShell, `wl-copy` / `wl-paste`, `xclip`, `xsel`): run in
//! a process group of their own, their text given or read, waited for a while at most.

use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{POLL, wait_for};

/// How long a clipboard program is waited for, the text it is given included (another program may hold
/// the selection and not answer; review R1v F6: 10 s for the text came before these 2 s).
const CALL_WAIT: Duration = Duration::from_secs(2);
/// How long the output of a program that ended is waited for (a child of its may hold the pipe).
const OUTPUT_WAIT: Duration = Duration::from_millis(200);

pub(super) fn command(program: &str, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.args(args);
    command
}

/// What `command` writes, `None` when it fails (an empty clipboard, for the desktop's programs).
pub(super) fn read_program(mut command: Command) -> io::Result<Option<String>> {
    use std::os::unix::process::CommandExt;
    // A process group of its own: a child it leaves holding the pipe ends with it (review R1v F8).
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = command.spawn()?;
    let mut out = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no output"))?;
    let reader = std::thread::Builder::new()
        .name("clipboard".to_string())
        .spawn(move || {
            let mut bytes = Vec::new();
            out.read_to_end(&mut bytes).map(|_| bytes)
        })?;
    let status = wait_for(&mut child, CALL_WAIT)?;
    // Joined only once it ended: a pipe still held by what the program left is not waited for.
    let ended = Instant::now();
    while !reader.is_finished() && ended.elapsed() < OUTPUT_WAIT {
        std::thread::sleep(POLL);
    }
    if !reader.is_finished() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "The program holding the clipboard left its output open",
        ));
    }
    let bytes = reader
        .join()
        .map_err(|_| io::Error::other("the clipboard's reader stopped"))??;
    Ok(status
        .success()
        .then(|| String::from_utf8_lossy(&bytes).into_owned()))
}

/// Runs `command` with `input`. Its process group is its own: X11's and Wayland's programs stay to hand
/// the text out, and Ctrl+C or the terminal closing does not take it away.
pub(super) fn write_program(command: Command, input: Vec<u8>) -> io::Result<()> {
    write_program_within(command, input, CALL_WAIT)
}

/// [`write_program`] waited for `limit` at most (a picture: PowerShell started from WSL loads its forms
/// first, review of U10 B1).
pub(super) fn write_program_within(
    mut command: Command,
    input: Vec<u8>,
    limit: Duration,
) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = command.spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("no input"))?;
    let writer = std::thread::Builder::new()
        .name("clipboard".to_string())
        .spawn(move || stdin.write_all(&input))?;
    // One wait for taking the text and answering.
    let started = Instant::now();
    while !writer.is_finished() && started.elapsed() < limit {
        std::thread::sleep(POLL);
    }
    let status = wait_for(&mut child, limit.saturating_sub(started.elapsed()))?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "the clipboard's program failed ({status})"
        )))
    }
}
