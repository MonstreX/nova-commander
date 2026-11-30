//! The user screen's runners (ADR-0006, Windows): every command line is a runner process of its own,
//! started on the pseudo console one after another; a line's end is its process's exit, and what could
//! not be started comes back through the runner's exit code.

use std::collections::VecDeque;
use std::io;

use portable_pty::{Child, CommandBuilder, SlavePty};

use super::super::pty::{Pty, to_io};
use super::super::runner;
use crate::platform::process::ExecuteFailure;

pub(super) struct Runners {
    /// Kept open: every runner is started on it.
    slave: Box<dyn SlavePty + Send>,
    running: Option<Running>,
    /// Runners waiting for the running one to end (a line entered while the previous one is shown).
    waiting: VecDeque<Start>,
    /// What could not be started, with its line, until someone reports it.
    failures: VecDeque<(String, ExecuteFailure)>,
}

struct Start {
    command: CommandBuilder,
    show_only: bool,
    line: String,
}

struct Running {
    child: Box<dyn Child + Send + Sync>,
    show_only: bool,
    line: String,
}

impl Runners {
    pub(super) fn new(slave: Box<dyn SlavePty + Send>) -> Self {
        Self {
            slave,
            running: None,
            waiting: VecDeque::new(),
            failures: VecDeque::new(),
        }
    }

    pub(super) fn start(
        &mut self,
        command: CommandBuilder,
        show_only: bool,
        line: &str,
    ) -> io::Result<()> {
        self.waiting.push_back(Start {
            command,
            show_only,
            line: line.to_string(),
        });
        self.start_next()
    }

    fn start_next(&mut self) -> io::Result<()> {
        if self.running.is_some() {
            return Ok(());
        }
        let Some(start) = self.waiting.pop_front() else {
            return Ok(());
        };
        let child = self.slave.spawn_command(start.command).map_err(to_io)?;
        self.running = Some(Running {
            child,
            show_only: start.show_only,
            line: start.line,
        });
        Ok(())
    }

    /// The command line that runs, or waits to run.
    pub(super) fn running_line(&self) -> Option<&str> {
        self.running
            .iter()
            .filter(|running| !running.show_only)
            .map(|running| running.line.as_str())
            .chain(
                self.waiting
                    .iter()
                    .filter(|start| !start.show_only)
                    .map(|start| start.line.as_str()),
            )
            .next()
    }

    pub(super) fn take_failure(&mut self) -> Option<(String, ExecuteFailure)> {
        self.failures.pop_front()
    }

    #[cfg(all(test, windows))]
    pub(super) fn has_failure(&self) -> bool {
        !self.failures.is_empty()
    }

    #[cfg(all(test, windows))]
    pub(super) fn push_failure(&mut self, line: &str, failure: ExecuteFailure) {
        self.failures.push_back((line.to_string(), failure));
    }

    /// Feeds output into the screen and starts the next runner when one ended. Returns whether
    /// anything changed.
    pub(super) fn pump(&mut self, pty: &mut Pty) -> io::Result<bool> {
        let received = pty.pump()?;
        let status = match &mut self.running {
            Some(running) => running.child.try_wait()?,
            None => None,
        };
        let ended = status.is_some();
        if let Some(status) = status {
            if let Some(running) = self.running.take()
                && let Some(failure) = runner::failure_of(status.exit_code())
            {
                self.failures.push_back((running.line, failure));
            }
            self.start_next()?;
        }
        Ok(received || ended)
    }

    /// True while a command (not only a shown line) runs or waits to run.
    pub(super) fn has_command(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|running| !running.show_only)
            || self.waiting.iter().any(|start| !start.show_only)
    }
}

impl Drop for Runners {
    fn drop(&mut self) {
        // The command may already have ended; there is nothing useful to do with a kill error here.
        if let Some(running) = &mut self.running {
            let _ = running.child.kill();
        }
    }
}
