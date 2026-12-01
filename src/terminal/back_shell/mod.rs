//! far2l's back shell (its `VTShell`: the behaviour, not the code; ADR-0017 addendum 3): on Linux the
//! command line runs in one shell kept in the user screen's pseudo terminal for the program's life, so
//! its aliases, functions, variables and `cd` stay from line to line. The shell (`$SHELL -i`) is started
//! on first need; each line goes into a script it sources (`script`), its output hidden until the line's
//! start mark and shown until its exit mark, which carries the code; the folder a line ended in comes
//! back for the panel. A shell that ends (`exit`) is started again with the next line.

use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use portable_pty::{Child, SlavePty};

use super::pty::{self, Pty, to_io};
use crate::platform::process::ExecuteFailure;

mod marks;
mod script;
#[cfg(test)]
mod tests;

use marks::{Marks, Piece};

/// How often the start is typed again until the shell answers (far2l's 300 ms).
const RETYPE: Duration = Duration::from_millis(300);
/// How long a shell may take to answer at all (far2l's `SHELL_TIMEOUT`).
const STARTUP_LIMIT: Duration = Duration::from_secs(20);

/// A line given, to run when the shell is free.
struct Job {
    dir: PathBuf,
    line: String,
    /// What the prompt line shows of it.
    shown: String,
}

/// The line the shell runs.
struct Command {
    line: String,
    start: String,
    exit: String,
    script: PathBuf,
}

enum State {
    /// No shell: one is started with the next line.
    Down,
    /// Its output hidden until it prints `mark`.
    Starting {
        mark: String,
        typed: Instant,
        since: Instant,
    },
    /// Waiting for a line; what it prints is hidden.
    Idle,
    /// The line typed; hidden until its start mark.
    Typed(Command),
    /// The line's output shows until its exit mark.
    Running(Command),
}

pub(super) struct BackShell {
    /// Kept open: the shell is started on it again after it ended.
    slave: Box<dyn SlavePty + Send>,
    /// The shell's program: far2l's choice (`platform::process::back_shell_program`).
    program: std::ffi::OsString,
    /// Its words before `-i` and its variables over the program's (the tests': no rc files, no history).
    extra: (Vec<std::ffi::OsString>, Vec<(String, String)>),
    child: Option<Box<dyn Child + Send + Sync>>,
    state: State,
    marks: Marks,
    waiting: VecDeque<Job>,
    /// Where the last line that ended well left the shell.
    folder: Option<PathBuf>,
    failures: VecDeque<(String, ExecuteFailure)>,
    /// The scripts' folder, the program's own and its user's only: made new with the first line (review
    /// of the Linux implementation B7: a folder of a known name in `/tmp` another user made first was
    /// taken, and the scripts sourced from it).
    scripts: Option<PathBuf>,
    serial: u32,
}

impl BackShell {
    /// The shell far2l's `VTShell_GetSystemShell` chooses: bash, dash, then `$SHELL` if it speaks POSIX.
    pub(super) fn new(slave: Box<dyn SlavePty + Send>) -> Self {
        let shell = Self::with_shell(slave, crate::platform::process::back_shell_program());
        // The tests' screens too: never the user's rc files nor history (review E7).
        #[cfg(test)]
        let shell = shell.quiet();
        shell
    }

    /// A bash for the tests (`quiet`; they run on Unix).
    #[cfg(all(test, unix))]
    pub(super) fn for_tests(slave: Box<dyn SlavePty + Send>) -> Self {
        Self::with_shell(slave, "bash").quiet()
    }

    /// No rc file read (bash's `--norc --noprofile`), no history kept: the tests never run the user's
    /// `~/.bashrc` (its sudo prompt) nor write their lines into the user's history (review of the Linux
    /// implementation E7).
    #[cfg(test)]
    fn quiet(mut self) -> Self {
        let bash = std::path::Path::new(&self.program)
            .file_name()
            .is_some_and(|name| name == "bash");
        if bash {
            self.extra.0 = vec!["--norc".into(), "--noprofile".into()];
        }
        self.extra.1 = vec![("HISTFILE".to_string(), "/dev/null".to_string())];
        self
    }

    pub(super) fn with_shell(
        slave: Box<dyn SlavePty + Send>,
        program: impl Into<std::ffi::OsString>,
    ) -> Self {
        Self {
            slave,
            program: program.into(),
            extra: (Vec::new(), Vec::new()),
            child: None,
            state: State::Down,
            marks: Marks::default(),
            waiting: VecDeque::new(),
            folder: None,
            failures: VecDeque::new(),
            scripts: None,
            serial: 0,
        }
    }

    /// Runs `line` in `dir` after the lines given before it; `shown` is what its prompt line shows.
    pub(super) fn run(&mut self, pty: &mut Pty, dir: &Path, line: &str, shown: &str) {
        self.waiting.push_back(Job {
            dir: dir.to_path_buf(),
            line: line.to_string(),
            shown: shown.to_string(),
        });
        self.next(pty);
    }

    /// The line that runs or waits to run.
    pub(super) fn running_line(&self) -> Option<&str> {
        match &self.state {
            State::Typed(command) | State::Running(command) => Some(command.line.as_str()),
            _ => self.waiting.front().map(|job| job.line.as_str()),
        }
    }

    pub(super) fn has_command(&self) -> bool {
        matches!(self.state, State::Typed(_) | State::Running(_)) || !self.waiting.is_empty()
    }

    pub(super) fn take_failure(&mut self) -> Option<(String, ExecuteFailure)> {
        self.failures.pop_front()
    }

    #[cfg(all(test, windows))]
    pub(super) fn has_failure(&self) -> bool {
        !self.failures.is_empty()
    }

    pub(super) fn take_folder(&mut self) -> Option<PathBuf> {
        self.folder.take()
    }

    /// Reads the shell's output: marks move the state, the running line's text goes to the screen.
    /// Returns whether anything changed.
    pub(super) fn pump(&mut self, pty: &mut Pty) -> io::Result<bool> {
        let output = pty.take_output();
        self.take(pty, &output)
    }

    /// As [`BackShell::pump`], waiting up to `timeout` for output.
    #[cfg(test)]
    pub(super) fn pump_waiting(&mut self, pty: &mut Pty, timeout: Duration) -> io::Result<bool> {
        let output = pty.take_output_waiting(timeout);
        self.take(pty, &output)
    }

    fn take(&mut self, pty: &mut Pty, output: &[u8]) -> io::Result<bool> {
        let mut changed = !output.is_empty();
        for piece in self.marks.feed(output) {
            match piece {
                Piece::Text(text) if matches!(self.state, State::Running(_) | State::Down) => {
                    pty.show(&text)?;
                }
                Piece::Text(_) => {}
                Piece::Mark(mark) => changed |= self.mark(pty, &mark)?,
            }
        }
        changed |= self.check_shell(pty)?;
        self.next(pty);
        Ok(changed)
    }

    /// A mark of the shell's: the start answered, the line begun, the line ended with its code.
    fn mark(&mut self, pty: &mut Pty, mark: &str) -> io::Result<bool> {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Starting { mark: wanted, .. } if wanted == mark => Ok(true),
            State::Typed(command) if command.start == mark => {
                self.state = State::Running(command);
                Ok(true)
            }
            State::Typed(command) | State::Running(command)
                if script::exit_code(mark, &command.exit).is_some() =>
            {
                self.finish(pty, &command)?;
                Ok(true)
            }
            // Another wait's mark, late: nothing changes.
            other => {
                self.state = other;
                Ok(false)
            }
        }
    }

    /// The line ended: the folder it left, its script gone, the screen on a new line.
    fn finish(&mut self, pty: &mut Pty, command: &Command) -> io::Result<()> {
        let pwd = command.script.with_extension("pwd");
        if let Ok(bytes) = std::fs::read(&pwd) {
            let folder = bytes.strip_suffix(b"\n").unwrap_or(&bytes);
            if !folder.is_empty() {
                // Every byte of it (review A5): a folder whose name is no UTF-8 too.
                self.folder = Some(crate::platform::files::path_of_bytes(folder));
            }
        }
        let _ = std::fs::remove_file(&command.script);
        let _ = std::fs::remove_file(&pwd);
        if pty.mid_line() {
            pty.show(b"\r\n")?;
        }
        Ok(())
    }

    /// A shell that ended (`exit`, killed) ends its line; one that never answers is given up.
    fn check_shell(&mut self, pty: &mut Pty) -> io::Result<bool> {
        let ended = match &mut self.child {
            Some(child) => child.try_wait()?.is_some(),
            None => false,
        };
        if ended {
            self.child = None;
            if let State::Typed(command) | State::Running(command) =
                std::mem::replace(&mut self.state, State::Down)
            {
                self.finish(pty, &command)?;
            }
            return Ok(true);
        }
        if let State::Starting { mark, typed, since } = &mut self.state {
            if since.elapsed() > STARTUP_LIMIT {
                return self.give_up(pty).map(|()| true);
            }
            if typed.elapsed() >= RETYPE {
                *typed = Instant::now();
                let start = script::startup(mark);
                pty.send(start.as_bytes())?;
            }
        }
        Ok(false)
    }

    /// far2l's notice when the shell does not talk: the lines waiting are reported.
    fn give_up(&mut self, pty: &mut Pty) -> io::Result<()> {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
        }
        self.child = None;
        self.state = State::Down;
        pty.show(b"\r\nThe shell does not answer; please make sure it is bash.\r\n")?;
        let error = io::Error::new(
            io::ErrorKind::TimedOut,
            crate::lang::msg!(ShellNoAnswer, "the shell does not answer").text(),
        );
        while let Some(job) = self.waiting.pop_front() {
            let failure = ExecuteFailure::CannotExecute {
                interpreter: true,
                error: io::Error::new(error.kind(), error.to_string()),
            };
            self.failures.push_back((job.line, failure));
        }
        Ok(())
    }

    /// The next line when the shell is free; the shell started when there is none.
    fn next(&mut self, pty: &mut Pty) {
        if self.waiting.is_empty() {
            return;
        }
        match self.state {
            State::Down => {
                if let Err(error) = self.start_shell(pty) {
                    while let Some(job) = self.waiting.pop_front() {
                        let failure = ExecuteFailure::CannotExecute {
                            interpreter: true,
                            error: io::Error::new(error.kind(), error.to_string()),
                        };
                        self.failures.push_back((job.line, failure));
                    }
                }
            }
            State::Idle => {
                if let Some(job) = self.waiting.pop_front()
                    && let Err(error) = self.type_line(pty, job)
                {
                    let _ = pty.show(format!("\r\n{error}\r\n").as_bytes());
                }
            }
            _ => {}
        }
    }

    /// far2l's `ExecLeaderProcess`: the user's shell, interactive, keeping lines that start with a
    /// space out of its history.
    fn start_shell(&mut self, pty: &mut Pty) -> io::Result<()> {
        let mut command = pty::command(&self.program);
        command.args(&self.extra.0);
        command.arg("-i");
        for (name, value) in &self.extra.1 {
            command.env(name, value);
        }
        let history = script::histcontrol(std::env::var("HISTCONTROL").ok().as_deref());
        command.env("HISTCONTROL", history);
        command.env("TERM", "xterm-256color");
        if let Some(home) = std::env::var_os("HOME") {
            command.cwd(home);
        }
        self.child = Some(self.slave.spawn_command(command).map_err(to_io)?);
        let mark = script::new_mark();
        pty.send(format!("\n{}", script::startup(&mark)).as_bytes())?;
        let now = Instant::now();
        self.state = State::Starting {
            mark,
            typed: now,
            since: now,
        };
        Ok(())
    }

    /// Writes the line's script, shows its prompt line and types it into the shell.
    fn type_line(&mut self, pty: &mut Pty, job: Job) -> io::Result<()> {
        self.serial += 1;
        let file = self.scripts()?.join(format!("command-{}.sh", self.serial));
        let (start, exit) = (script::new_mark(), format!("{}:", script::new_mark()));
        let text = script::script(
            &job.dir,
            &job.line,
            &start,
            &exit,
            &file.with_extension("pwd"),
        );
        write_new(&file, &text)?;
        show_prompt(pty, &job.dir, &job.shown)?;
        pty.send(script::typed(&file, &exit).as_bytes())?;
        self.state = State::Typed(Command {
            line: job.line,
            start,
            exit,
            script: file,
        });
        Ok(())
    }

    /// The scripts' folder, made on first need: each back shell its own (the tests run several in one
    /// process).
    fn scripts(&mut self) -> io::Result<PathBuf> {
        if let Some(scripts) = &self.scripts {
            return Ok(scripts.clone());
        }
        let base = crate::platform::files::runtime_folder();
        // Those of a program that crashed or was killed go first.
        crate::platform::files::remove_dead_private_folders(&base, "nova-commander-shell");
        let made = crate::platform::files::new_private_folder(&base, "nova-commander-shell")?;
        self.scripts = Some(made.clone());
        Ok(made)
    }

    /// Ends the shell, whatever it runs.
    pub(super) fn kill(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
        }
    }
}

impl Drop for BackShell {
    fn drop(&mut self) {
        self.kill();
        if let Some(scripts) = &self.scripts {
            let _ = std::fs::remove_dir_all(scripts);
        }
    }
}

/// `text` in the new file `path`, never one there already (its user's only on Unix); a name's bytes that
/// are no UTF-8 written as they are (`os_bytes`: far2l's escaping undone, review A5).
fn write_new(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write;
    let bytes = crate::platform::files::os_bytes(text);
    crate::platform::files::create_new_private(path)?.write_all(&bytes)
}

/// The line starting the file `path` of a panel at `dir`, and what its prompt line shows: far2l's
/// `./name` in its own folder, else the whole path; nothing in the name means anything to the shell.
pub(super) fn file_line(dir: &Path, path: &Path) -> (String, String) {
    let name = path.file_name().map_or_else(String::new, |name| {
        crate::platform::files::name_text(name).into_owned()
    });
    let line = if path.parent() == Some(dir) {
        format!("./{}", script::quoted(&name))
    } else {
        script::quoted(&crate::platform::files::path_text(path))
    };
    (line, name)
}

/// The prompt line as far2l prints it before a command (`$p$# `): the folder, `$` (`#` for root), the
/// line; on a line of its own.
pub(super) fn show_prompt(pty: &mut Pty, dir: &Path, line: &str) -> io::Result<()> {
    if pty.mid_line() {
        pty.show(b"\r\n")?;
    }
    let mark = crate::platform::process::prompt_mark();
    let shown = crate::platform::files::path_text(dir);
    let folder = crate::platform::process::prompt_path(&shown);
    pty.show(format!("{folder}{mark}{line}\r\n").as_bytes())
}
