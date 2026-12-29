//! FAR's user screen (ADR-0006, ADR-0044): the output of all commands one continuous screen. On Windows
//! it is the program's own console (`console_session`, exactly as FAR); where the system's shell keeps
//! the command line (Linux, far2l's model: `platform::process::COMMANDS_IN_SHELL`), one shell runs every
//! line in a pseudo terminal (`back_shell`). The tests on Windows run the console session in a pseudo
//! console (`runners`): the console they are in is the developer's.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use super::back_shell::{self, BackShell};
use super::console_session::ConsoleSession;
use super::pty::Pty;
use super::{Environment, Order, ShellView, Work};
use crate::platform::process::{COMMANDS_IN_SHELL, ExecuteFailure};
use crate::platform::user_console::ConsoleScreen;

#[cfg(test)]
mod runners;

pub struct UserScreen {
    engine: Engine,
}

/// Who runs the lines, on which screen.
enum Engine {
    Console(ConsoleSession),
    Shell(Box<Pty>, Box<BackShell>),
    #[cfg(test)]
    Runners(Box<Pty>, runners::Runners),
}

/// What the user screen shows, for drawing.
pub enum ScreenView<'a> {
    Console {
        screen: &'a ConsoleScreen,
        /// The console keeps the same cells with their exact colours.
        exact: bool,
    },
    Shell(ShellView<'a>),
}

impl UserScreen {
    pub fn new(rows: u16, cols: u16) -> io::Result<Self> {
        let engine = if COMMANDS_IN_SHELL {
            let (pty, slave) = Pty::open(rows, cols)?;
            Engine::Shell(Box::new(pty), Box::new(BackShell::new(slave)))
        } else {
            Self::on_console(rows, cols)?
        };
        Ok(Self { engine })
    }

    /// On the program's own console; a test's lines run in a pseudo console of their own, each in a
    /// process that comes here for the real one.
    fn on_console(rows: u16, cols: u16) -> io::Result<Engine> {
        #[cfg(test)]
        if !super::runner::is_runner() {
            let (pty, slave) = Pty::open(rows, cols)?;
            let runners = runners::Runners::new(slave);
            return Ok(Engine::Runners(Box::new(pty), runners));
        }
        let mut session = ConsoleSession::open()?;
        session.resize(rows, cols);
        Ok(Engine::Console(session))
    }

    /// The rows the program keeps under its command line (the key bar's), for the lines run next.
    pub fn set_gap(&mut self, rows: u16) {
        match &mut self.engine {
            Engine::Console(session) => session.set_gap(rows),
            Engine::Shell(..) => {}
            #[cfg(test)]
            Engine::Runners(_, runners) => runners.set_gap(rows),
        }
    }

    /// The pseudo console's screen; none where the console is the program's own.
    fn emulated(&self) -> Option<&vt100::Screen> {
        match &self.engine {
            Engine::Console(_) => None,
            Engine::Shell(pty, _) => Some(pty.screen()),
            #[cfg(test)]
            Engine::Runners(pty, _) => Some(pty.screen()),
        }
    }

    #[cfg(test)]
    pub fn screen(&self) -> &vt100::Screen {
        self.emulated().expect("the tests' screens are emulated")
    }

    /// The screen row by row: a row written whole counts as wrapped into the next one for `contents`.
    #[cfg(test)]
    pub fn text(&self) -> String {
        let (_, columns) = self.screen().size();
        let rows: Vec<String> = (self.screen().rows(0, columns.get()))
            .map(|row| row.trim_end().to_string())
            .collect();
        rows.join("\n")
    }

    /// The whole screen, for drawing.
    pub fn view(&self) -> Option<ScreenView<'_>> {
        if let Engine::Console(session) = &self.engine {
            return Some(ScreenView::Console {
                screen: session.screen(),
                exact: session.is_exact(),
            });
        }
        self.shell_view().map(ScreenView::Shell)
    }

    /// The pseudo console's whole screen, for drawing and the mouse.
    pub fn shell_view(&self) -> Option<ShellView<'_>> {
        let screen = self.emulated()?;
        let (rows, _) = screen.size();
        Some(ShellView {
            screen,
            rows: (0..rows.get()).collect(),
        })
    }

    /// Takes `order` in after the ones given before: its prompt line, then its command's output, with the
    /// program's environment changes. The back shell keeps its own environment, and what it is asked for is
    /// only a line, a file or a prompt: the rest it carries out itself.
    pub fn give(&mut self, order: Order, environment: &Environment) -> io::Result<()> {
        match &mut self.engine {
            Engine::Console(session) => {
                session.give(order, environment);
                Ok(())
            }
            Engine::Shell(pty, shell) => {
                let prompt = order.prompt_text();
                let shown = |text: &str| format!("{prompt}{text}");
                let line_shown = order.shown.as_deref().unwrap_or_default();
                match &order.work {
                    Work::Line(line) => {
                        shell.run(pty, &order.dir, line, &shown(line_shown));
                    }
                    Work::File(path) => {
                        let (line, name) = back_shell::file_line(&order.dir, path);
                        shell.run(pty, &order.dir, &line, &shown(&name));
                    }
                    _ => return back_shell::show_prompt(pty, &shown(line_shown)),
                }
                Ok(())
            }
            #[cfg(test)]
            Engine::Runners(_, runners) => runners.give(order, environment),
        }
    }

    /// `text` onto the screen as the program's own lines (FAR's version at the start).
    pub fn show_text(&mut self, text: &str) -> io::Result<()> {
        let emulated = |pty: &mut Pty| pty.show(text.replace('\n', "\r\n").as_bytes());
        match &mut self.engine {
            Engine::Console(session) => session.show_text(text),
            Engine::Shell(pty, _) => emulated(pty),
            #[cfg(test)]
            Engine::Runners(pty, _) => emulated(pty),
        }
    }

    /// The command line that runs, or waits to run.
    pub fn running_line(&self) -> Option<&str> {
        match &self.engine {
            Engine::Console(session) => session.running_line(),
            Engine::Shell(_, shell) => shell.running_line(),
            #[cfg(test)]
            Engine::Runners(_, runners) => runners.running_line(),
        }
    }

    /// The console's title while a command has it; none where the console is not the program's own.
    pub fn title(&self) -> Option<&str> {
        self.session()?.title()
    }

    /// A line that could not be started, and why.
    pub fn take_failure(&mut self) -> Option<(String, ExecuteFailure)> {
        match &mut self.engine {
            Engine::Console(session) => session.take_failure(),
            Engine::Shell(_, shell) => shell.take_failure(),
            #[cfg(test)]
            Engine::Runners(_, runners) => runners.take_failure(),
        }
    }

    /// The folder the back shell's last line ended in, once (far2l's panel follows it); never on the
    /// program's own console, whose `cd` the program carries out itself.
    pub fn take_folder(&mut self) -> Option<PathBuf> {
        match &mut self.engine {
            Engine::Shell(_, shell) => shell.take_folder(),
            _ => None,
        }
    }

    /// Feeds output into the screen and moves the lines on. Returns whether anything changed.
    pub fn pump(&mut self) -> io::Result<bool> {
        match &mut self.engine {
            Engine::Console(session) => session.pump(),
            Engine::Shell(pty, shell) => shell.pump(pty),
            #[cfg(test)]
            Engine::Runners(pty, runners) => runners.pump(pty),
        }
    }

    /// True while a command (not only a shown line) runs or waits to run: its output is on screen and
    /// keys go to it.
    pub fn has_command(&self) -> bool {
        match &self.engine {
            Engine::Console(session) => session.has_command(),
            Engine::Shell(_, shell) => shell.has_command(),
            #[cfg(test)]
            Engine::Runners(_, runners) => runners.has_command(),
        }
    }

    /// Keys for the running command (Ctrl+C is byte 3); on the program's own console it reads them
    /// itself.
    pub fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        match &mut self.engine {
            Engine::Console(_) => Ok(()),
            Engine::Shell(pty, _) => pty.send(bytes),
            #[cfg(test)]
            Engine::Runners(pty, _) => pty.send(bytes),
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16) -> io::Result<()> {
        match &mut self.engine {
            Engine::Console(session) => {
                session.resize(rows, cols);
                Ok(())
            }
            Engine::Shell(pty, _) => pty.resize(rows, cols),
            #[cfg(test)]
            Engine::Runners(pty, _) => pty.resize(rows, cols),
        }
    }

    /// The session of the program's own console, where it runs the commands.
    fn session(&self) -> Option<&ConsoleSession> {
        match &self.engine {
            Engine::Console(session) => Some(session),
            _ => None,
        }
    }

    fn session_mut(&mut self) -> Option<&mut ConsoleSession> {
        match &mut self.engine {
            Engine::Console(session) => Some(session),
            _ => None,
        }
    }

    /// Whether the next [`Self::pump`] writes to the program's own console.
    pub fn is_console_wanted(&self) -> bool {
        self.session()
            .is_some_and(ConsoleSession::is_console_wanted)
    }

    /// Whether the program's own console is a command's now.
    pub fn is_console_given(&self) -> bool {
        self.session().is_some_and(ConsoleSession::is_console_given)
    }

    /// Waits for the command the console was given to, `timeout` at most.
    pub fn wait(&mut self, timeout: Duration) {
        if let Some(session) = self.session_mut() {
            session.wait(timeout);
        }
    }

    /// Whether the program's own console was written to since the last call.
    pub fn take_written(&mut self) -> bool {
        self.session_mut().is_some_and(ConsoleSession::take_written)
    }

    /// Whether the user left a command its console since the last call.
    pub fn take_left(&mut self) -> bool {
        self.session_mut().is_some_and(ConsoleSession::take_left)
    }

    /// The program ends: its own console shows the user screen.
    pub fn close(&mut self) -> io::Result<()> {
        self.session_mut().map_or(Ok(()), ConsoleSession::close)
    }

    #[cfg(all(test, windows))]
    pub(crate) fn push_failure(&mut self, line: &str, failure: ExecuteFailure) {
        if let Engine::Runners(_, runners) = &mut self.engine {
            runners.push_failure(line, failure);
        }
    }

    #[cfg(test)]
    pub(crate) fn pump_waiting(&mut self, timeout: Duration) -> io::Result<bool> {
        match &mut self.engine {
            Engine::Console(session) => {
                session.wait(timeout);
                session.pump()
            }
            Engine::Shell(pty, shell) => shell.pump_waiting(pty, timeout),
            Engine::Runners(pty, runners) => {
                let received = pty.pump_waiting(timeout)?;
                Ok(runners.pump(pty)? || received)
            }
        }
    }
}

#[cfg(test)]
mod tests;
