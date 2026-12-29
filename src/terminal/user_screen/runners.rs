//! The tests' user screen (Windows): every command line is a runner process of its own on a pseudo
//! console (`terminal::runner`), one after another; a line's end is its process's exit, and what could
//! not be started comes back through the runner's exit code.

use std::collections::VecDeque;
use std::io;

use portable_pty::{Child, CommandBuilder, SlavePty};

use super::super::pty::{Pty, to_io};
use super::super::runner;
use super::super::{Environment, Order};
use crate::platform::process::ExecuteFailure;

pub(super) struct Runners {
    /// Kept open: every runner is started on it.
    slave: Box<dyn SlavePty + Send>,
    /// The rows under the command line.
    gap: u16,
    running: Option<Running>,
    /// Runners waiting for the running one to end (a line entered while the previous one is shown).
    waiting: VecDeque<Start>,
    /// What could not be started, with its line, until someone reports it.
    failures: VecDeque<(String, ExecuteFailure)>,
}

struct Start {
    process: CommandBuilder,
    /// What it runs; none for what the program itself shows.
    command: Option<String>,
}

struct Running {
    child: Box<dyn Child + Send + Sync>,
    command: Option<String>,
}

impl Runners {
    pub(super) fn new(slave: Box<dyn SlavePty + Send>) -> Self {
        Self {
            slave,
            gap: 0,
            running: None,
            waiting: VecDeque::new(),
            failures: VecDeque::new(),
        }
    }

    pub(super) fn set_gap(&mut self, rows: u16) {
        self.gap = rows;
    }

    pub(super) fn give(&mut self, order: Order, environment: &Environment) -> io::Result<()> {
        self.waiting.push_back(Start {
            process: runner::command(&order, self.gap, environment)?,
            command: order.command(),
        });
        self.start_next()
    }

    /// Whether anything runs or waits to.
    #[cfg(windows)]
    pub(super) fn is_busy(&self) -> bool {
        self.running.is_some() || !self.waiting.is_empty()
    }

    fn start_next(&mut self) -> io::Result<()> {
        if self.running.is_some() {
            return Ok(());
        }
        let Some(start) = self.waiting.pop_front() else {
            return Ok(());
        };
        let child = self.slave.spawn_command(start.process).map_err(to_io)?;
        self.running = Some(Running {
            child,
            command: start.command,
        });
        Ok(())
    }

    /// The command line that runs, or waits to run.
    pub(super) fn running_line(&self) -> Option<&str> {
        let running = self.running.iter().map(|running| &running.command);
        let waiting = self.waiting.iter().map(|start| &start.command);
        running.chain(waiting).find_map(Option::as_deref)
    }

    pub(super) fn take_failure(&mut self) -> Option<(String, ExecuteFailure)> {
        self.failures.pop_front()
    }

    #[cfg(windows)]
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
                self.failures
                    .push_back((running.command.unwrap_or_default(), failure));
            }
            self.start_next()?;
        }
        Ok(received || ended)
    }

    /// True while a command (not only a shown line) runs or waits to run.
    pub(super) fn has_command(&self) -> bool {
        self.running_line().is_some()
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
