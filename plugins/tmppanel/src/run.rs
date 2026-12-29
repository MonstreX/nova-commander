//! `tmp:<command` (FAR's TmpPanel `run_command`, `TmpPanel.cpp:237-302`): `%COMSPEC% /c command`, `%VAR%`
//! expanded, run in the program's folder - or in `dir` for a command written `|dir|command` - its output
//! and errors (one pipe, in the order written, as FAR's one file) read as a list file's lines; a `|dir|`
//! that is not there runs nothing (FAR's `CreateProcess` fails); the plugin waits for it as FAR does, with
//! no limit. Ours differs where FAR's way is a fault: the output comes through a pipe, not a temporary file;
//! `|dir|` is not handed to the command interpreter, which would take its bars for pipes; the command gets
//! no keyboard (its input is empty) and no window of the console, so it cannot draw over the program's
//! screen; while it runs a message names it instead of the console's title, and Esc on it stops the command
//! with all it started (ADR-0019 §5): nothing is taken then. Off Windows (far2l's TmpPanel) the command
//! runs by `/bin/sh -c` in a process group of its own, and its output is the locale's UTF-8.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nc_plugin_sdk::CodePage;
use nc_plugin_sdk::system::{Job, keep_library_loaded};

use crate::{ITEM, TmpPanel, listfile};

/// The command's working folder and the command itself: `|dir|command` split (FAR's `ParseParam`).
pub fn work_folder(command: &str, folder: Option<&Path>) -> (Option<PathBuf>, String) {
    match listfile::parse_param(command) {
        Some((dir, rest)) if !dir.is_empty() => (
            Some(PathBuf::from(listfile::expand_env(dir))),
            rest.to_string(),
        ),
        _ => (folder.map(Path::to_path_buf), command.to_string()),
    }
}

impl TmpPanel {
    /// The lines `command` wrote; none when it could not run.
    pub(crate) fn run_output(&self, command: &str, folder: Option<&Path>) -> Option<Vec<String>> {
        let (dir, command) = work_folder(command, folder);
        let line = listfile::expand_env(&command);
        self.host.busy(ITEM.text(), &[&line]);
        let host = self.host;
        let bytes = output(&line, dir.as_deref(), &|| host.cancelled())?;
        let console = move |line: &[u8]| {
            let decoded = if cfg!(windows) {
                host.decode(CodePage::Oem, line)
            } else {
                None
            };
            decoded.unwrap_or_else(|| String::from_utf8_lossy(line).into_owned())
        };
        Some(listfile::lines(&bytes, &console))
    }
}

/// How often a command that runs looks whether it was asked to stop.
const LOOK: Duration = Duration::from_millis(50);

/// What `line` writes to its output and its errors, in their order; none when it cannot start (in `dir`, a
/// folder that is not there included) or `stopped` says so while it runs (the command and what it started
/// are ended then: the SDK's `Job`, review of the Linux implementation E14).
pub fn output(line: &str, dir: Option<&Path>, stopped: &dyn Fn() -> bool) -> Option<Vec<u8>> {
    let (mut reader, writer) = std::io::pipe().ok()?;
    let mut process = nc_plugin_sdk::system::shell_command(line);
    process
        .stdin(Stdio::null())
        .stdout(writer.try_clone().ok()?)
        .stderr(writer);
    if let Some(dir) = dir {
        if !dir.is_dir() {
            return None;
        }
        process.current_dir(dir);
    }
    let mut job = Job::start(&mut process).ok()?;
    // The pipe's other ends are the command's alone now: its end ends the reading.
    drop(process);
    let (read, came) = channel();
    // A named thread, none to be had told as the command's failure (review R1v B6: `thread::spawn`
    // panicked then).
    let reading = std::thread::Builder::new()
        .name("nc-tmppanel-output".to_string())
        .spawn(move || {
            let mut bytes = Vec::new();
            let whole = std::io::Read::read_to_end(&mut reader, &mut bytes).is_ok();
            let _ = read.send(whole.then_some(bytes));
        });
    let Ok(reading) = reading else {
        job.end();
        return None;
    };
    loop {
        match came.recv_timeout(LOOK) {
            Ok(bytes) => {
                let_go(reading);
                // A command may close its output and go on.
                while job.wait_for(LOOK).ok()?.is_none() {
                    if stopped() {
                        job.end();
                        return None;
                    }
                }
                return bytes;
            }
            Err(RecvTimeoutError::Timeout) if stopped() => {
                job.end();
                let_go(reading);
                return None;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let_go(reading);
                return None;
            }
        }
    }
}

/// The reading thread at its end, the pipe closed with the command: waited for, as it runs in this library.
/// One still held (a program that left the command's job has the pipe) keeps the library loaded instead.
fn let_go(reading: JoinHandle<()>) {
    let until = Instant::now() + 4 * LOOK;
    while !reading.is_finished() {
        if Instant::now() >= until && keep_library_loaded() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let _ = reading.join();
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
