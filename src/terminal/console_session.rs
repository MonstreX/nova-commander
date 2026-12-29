//! FAR's console session (`console_session.cpp`, `execute.cpp`; ADR-0044): a command line runs in the
//! program's own console. What the user screen shows is written back where the panels were, the prompt
//! line under it, and the console is the command's, with the modes it had before the program; when it
//! ends the program takes the console back, makes room for its command line and keeps what is there.
//! The command runs beside the UI's thread: tasks go on, only the screen and the keys are the command's.

use std::collections::VecDeque;
use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel};
use std::time::Duration;

use super::pager::{self, Page};
use super::{Environment, Order, Work, builtin, start};
use crate::platform::input::{KeyRecord, key};
use crate::platform::process::{self, Ended, ExecuteFailure, ExecuteSource, Execution};
use crate::platform::user_console::{self, ConsoleScreen};

/// How a command ended, or why it did not start.
type Outcome = Result<Ended, ExecuteFailure>;

pub struct ConsoleSession {
    /// What the user screen shows: under the panels, by Ctrl+O, behind the next command.
    kept: ConsoleScreen,
    /// The console itself keeps a copy of `kept` with its exact colours.
    exact: bool,
    /// The rows under the command line (the key bar's).
    gap: u16,
    waiting: VecDeque<Start>,
    running: Option<Running>,
    failures: VecDeque<(String, ExecuteFailure)>,
    /// The console was written to: the program's whole screen has to be drawn again.
    written: bool,
    /// The user left the running command its console.
    left: bool,
}

struct Start {
    order: Order,
    /// What it runs, by its line or its file's path ([`Order::command`]).
    command: Option<String>,
    environment: Environment,
}

struct Running {
    /// None for a list the program itself shows.
    command: Option<String>,
    /// The line shown, the console's title meanwhile.
    shown: Option<String>,
    ended: Receiver<Outcome>,
    outcome: Option<Outcome>,
    /// The console's code pages, put back after the command (FAR's `RestoreCP`).
    pages: Option<(u32, u32)>,
}

/// FAR's `ConsoleDetachKey`, Ctrl+Shift+Tab; Windows Terminal keeps that one for its tabs, so
/// Ctrl+Shift+F12 as well.
fn is_detach_key(record: KeyRecord) -> bool {
    let held = record.control.modifiers();
    record.down
        && held.ctrl
        && held.shift
        && !held.alt
        && matches!(record.virtual_key, key::TAB | key::F12)
}

impl ConsoleSession {
    /// The session of the console the program is in; what it shows now is the user screen.
    pub fn open() -> io::Result<Self> {
        Ok(Self {
            kept: user_console::read_console_screen()?,
            exact: false,
            gap: 0,
            waiting: VecDeque::new(),
            running: None,
            failures: VecDeque::new(),
            written: false,
            left: false,
        })
    }

    pub fn set_gap(&mut self, rows: u16) {
        self.gap = rows;
    }

    /// What the user screen shows.
    pub fn screen(&self) -> &ConsoleScreen {
        &self.kept
    }

    /// Whether the console keeps [`Self::screen`] with its exact colours.
    pub fn is_exact(&self) -> bool {
        self.exact
    }

    /// Takes `order` in after the ones given before: it is begun with the next [`Self::pump`].
    pub fn give(&mut self, order: Order, environment: &Environment) {
        self.waiting.push_back(Start {
            command: order.command(),
            order,
            environment: environment.clone(),
        });
    }

    /// FAR's `ShowVersion`: `text` above the command line where the screen's bottom is free, else where
    /// the console's cursor stands.
    pub fn show_text(&mut self, text: &str) -> io::Result<()> {
        const ROWS: u16 = 5;
        let screen = user_console::read_console_screen()?;
        if screen.empty_rows_at_bottom(ROWS) >= ROWS {
            user_console::set_screen_cursor(0, screen.rows.saturating_sub(ROWS))?;
        }
        user_console::set_plain_colours();
        user_console::write_console(text)?;
        user_console::make_room(self.margin(true))?;
        self.keep()
    }

    /// Starts what waits and takes the console back from what ended. Whether anything happened.
    pub fn pump(&mut self) -> io::Result<bool> {
        let outcome = self.running.as_mut().and_then(Running::outcome);
        let mut happened = false;
        if let Some(outcome) = outcome {
            happened = true;
            self.end(outcome)?;
        }
        while self.running.is_none()
            && let Some(start) = self.waiting.pop_front()
        {
            happened = true;
            self.begin(start)?;
        }
        Ok(happened)
    }

    /// Waits for the running command's end, `timeout` at most; [`Self::pump`] then takes it.
    pub fn wait(&mut self, timeout: Duration) {
        if let Some(running) = &mut self.running
            && running.outcome.is_none()
        {
            running.outcome = match running.ended.recv_timeout(timeout) {
                Ok(outcome) => Some(outcome),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => Some(Ok(Ended::Code(1))),
            };
        }
    }

    /// Whether the next [`Self::pump`] writes to the console: what the program shows over it goes first.
    pub fn is_console_wanted(&self) -> bool {
        !self.waiting.is_empty() || self.running.is_some()
    }

    /// Whether the console is a command's now: not to be drawn on, its keys not to be read.
    pub fn is_console_given(&self) -> bool {
        self.running.is_some()
    }

    /// Whether the console was written to since the last call.
    pub fn take_written(&mut self) -> bool {
        std::mem::take(&mut self.written)
    }

    /// Whether the user left a command its console since the last call.
    pub fn take_left(&mut self) -> bool {
        std::mem::take(&mut self.left)
    }

    /// The command that runs, or waits to run.
    pub fn running_line(&self) -> Option<&str> {
        let running = self.running.iter().map(|running| &running.command);
        let waiting = self.waiting.iter().map(|start| &start.command);
        running.chain(waiting).find_map(Option::as_deref)
    }

    /// The console's title while a command or a list has it: its line, as shown (FAR's
    /// `console_session::command`).
    pub fn title(&self) -> Option<&str> {
        let running = self.running.iter().map(|running| &running.shown);
        let waiting = (self.waiting.iter())
            .filter(|start| !matches!(start.order.work, Work::Nothing | Work::Clear))
            .map(|start| &start.order.shown);
        running.chain(waiting).next()?.as_deref()
    }

    /// Whether a command (not only a shown line) runs or waits to run.
    pub fn has_command(&self) -> bool {
        self.running_line().is_some()
    }

    pub fn take_failure(&mut self) -> Option<(String, ExecuteFailure)> {
        self.failures.pop_front()
    }

    /// The console took another size: the last rows stay at the bottom (FAR's `SaveScreen::Resize`).
    pub fn resize(&mut self, rows: u16, columns: u16) {
        if (self.kept.rows, self.kept.columns) != (rows, columns) {
            self.kept = self.kept.resized(columns, rows);
            self.exact = false;
        }
    }

    /// The program ends: the user screen is what stays in the console, the cursor under it.
    pub fn close(&mut self) -> io::Result<()> {
        self.show_kept()?;
        user_console::set_plain_colours();
        user_console::set_screen_cursor(0, self.kept.rows.saturating_sub(1))
    }

    /// FAR's `margin`: the rows kept free for the key bar and the command line, and an empty one above
    /// them after a line.
    fn margin(&self, new_line: bool) -> u16 {
        self.gap + 1 + u16::from(new_line)
    }

    /// The user screen written over the panels, its command line's and key bar's rows empty.
    fn show_kept(&self) -> io::Result<()> {
        user_console::show_program_window()?;
        let free = self.margin(false);
        user_console::write_console_screen(&self.kept.with_empty_bottom(free))?;
        let shown = self.kept.rows.saturating_sub(free);
        if self.exact && shown > 0 {
            user_console::show_exact_cells(0, 0, shown - 1, self.kept.columns.saturating_sub(1));
        }
        Ok(())
    }

    /// FAR's `activate`: the user screen, and `order`'s prompt line, if it is shown, where the command
    /// line is.
    fn activate(&mut self, order: &Order, new_line: bool) -> io::Result<()> {
        self.written = true;
        self.show_kept()?;
        user_console::set_plain_colours();
        user_console::make_room(self.margin(new_line))?;
        user_console::set_screen_cursor(0, self.kept.rows.saturating_sub(1 + self.gap))?;
        user_console::show_console_cursor(true);
        if let Some(shown) = &order.shown {
            mark("D");
            mark("A");
            user_console::write_console(&order.prompt_text())?;
            mark("B");
            user_console::write_console(&format!("{shown}\n"))?;
        }
        mark("C");
        Ok(())
    }

    /// FAR's `deactivate` (its `snap`): room for the command line, and what is above it kept.
    fn settle(&mut self, new_line: bool) -> io::Result<()> {
        if new_line {
            user_console::make_room(2)?;
        }
        user_console::make_room(self.margin(new_line))?;
        self.keep()
    }

    fn keep(&mut self) -> io::Result<()> {
        user_console::show_program_window()?;
        self.kept = user_console::read_console_screen()?;
        user_console::keep_exact_screen();
        self.exact = true;
        self.written = true;
        Ok(())
    }

    fn begin(&mut self, start: Start) -> io::Result<()> {
        let new_line = start.order.adds_row();
        self.activate(&start.order, new_line)?;
        if carried_out(&start.order.work)? {
            mark(if new_line { "D;0" } else { "D" });
            return self.settle(new_line);
        }
        let pages = process::console_code_pages();
        if start.command.is_some() {
            user_console::give_console();
        }
        let page = Page {
            rows: self.kept.rows,
            columns: self.kept.columns,
            kept: self.margin(false),
        };
        let (command, shown) = (start.command.clone(), start.order.shown.clone());
        let (sender, ended) = channel();
        let started = std::thread::Builder::new().spawn(move || {
            // Nobody waits any more only when the program ends.
            let _ = sender.send(start.execute(page));
        });
        if let Err(error) = started {
            user_console::take_console()?;
            self.settle(true)?;
            return Err(error);
        }
        self.running = Some(Running {
            command,
            shown,
            ended,
            outcome: None,
            pages,
        });
        Ok(())
    }

    fn end(&mut self, outcome: Outcome) -> io::Result<()> {
        let Some(running) = self.running.take() else {
            return Ok(());
        };
        self.left |= matches!(outcome, Ok(Ended::Detached));
        // A command may take its console down with it (FAR's `wait_for_process_or_detach`).
        let renewed = matches!(outcome, Ok(Ended::Detached)) || user_console::is_console_lost();
        if renewed {
            user_console::renew_console()?;
        } else {
            user_console::take_console()?;
        }
        if let Some((input, output)) = running.pages {
            // Nothing to do about a console that will not take its own code pages back.
            process::set_console_code_pages(input, output);
        }
        if renewed {
            return self.settle(true);
        }
        match outcome {
            Ok(Ended::Code(code)) => mark(&format!("D;{code}")),
            Ok(Ended::InterpreterFailed) => {
                mark("D;1");
                tell_not_found(running.command.as_deref().unwrap_or_default());
            }
            Ok(Ended::Detached) => {}
            Err(failure) => {
                let command = running.command.unwrap_or_default();
                self.failures.push_back((command, failure));
            }
        }
        self.settle(true)
    }
}

impl Running {
    /// The command's end, once.
    fn outcome(&mut self) -> Option<Outcome> {
        self.outcome.take().or_else(|| match self.ended.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Ok(Ended::Code(1))),
        })
    }
}

impl Start {
    /// The command itself, waited for, or the list shown; on a thread of its own.
    fn execute(&self, page: Page) -> Outcome {
        let expanded;
        let source = match &self.order.work {
            Work::Line(line) => {
                expanded = self.environment.expand(line);
                ExecuteSource::Line(&expanded)
            }
            Work::File(path) => ExecuteSource::File(path),
            Work::List(lines) => {
                let shown = pager::show(
                    lines,
                    page,
                    &mut |line| user_console::write_console(&format!("{line}\n")),
                    &mut user_console::wait_console_key,
                );
                return Ok(Ended::Code(i32::from(shown.is_err())));
            }
            Work::Nothing | Work::Clear => return Ok(Ended::Code(0)),
        };
        start::execute(&Execution {
            source,
            dir: &self.order.dir,
            variables: self.environment.changes(),
            no_wait: false,
            run_as: false,
            detach_key: Some(is_detach_key),
        })
    }
}

/// What needs no thread is done here; false: the rest.
fn carried_out(work: &Work) -> io::Result<bool> {
    match work {
        Work::Nothing => Ok(true),
        Work::Clear => user_console::clear_console_screen().map(|()| true),
        Work::Line(line) => set_code_page(line),
        Work::File(_) | Work::List(_) => Ok(false),
    }
}

/// `chcp <number>` carried out here, as FAR's: the console's code pages stay changed for what follows.
/// False: the line is something else, or the interpreter's to refuse.
fn set_code_page(line: &str) -> io::Result<bool> {
    match builtin::code_page(line) {
        Some(page) if process::set_console_code_pages(page, page) => {
            user_console::write_console(&format!("{page}\n"))?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// The interpreter did not know `command`, most likely: a terminal may propose what to install (FAR's
/// `command_not_found`).
fn tell_not_found(command: &str) {
    let command: String = command.chars().filter(|ch| !ch.is_control()).collect();
    user_console::send_sequence(&format!("\x1b]9001;CmdNotFound;{command}\x1b\\"));
}

/// Where a prompt, a command and its output begin and end (FAR's `OSC 133`): a terminal's marks to
/// jump by.
fn mark(what: &str) {
    user_console::send_sequence(&format!("\x1b]133;{what}\x1b\\"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::input::ControlKeys;

    fn pressed(virtual_key: u16, control: ControlKeys) -> KeyRecord {
        KeyRecord {
            down: true,
            virtual_key,
            unit: 0,
            control,
        }
    }

    #[test]
    fn the_detach_key_is_ctrl_shift_tab_or_f12_and_nothing_near_it() {
        let ctrl_shift = ControlKeys {
            shift: true,
            right_ctrl: true,
            ..ControlKeys::default()
        };
        assert!(is_detach_key(pressed(key::TAB, ctrl_shift)));
        assert!(is_detach_key(pressed(key::F12, ctrl_shift)));
        let released = KeyRecord {
            down: false,
            ..pressed(key::TAB, ctrl_shift)
        };
        assert!(!is_detach_key(released));
        let with_alt = ControlKeys {
            left_alt: true,
            ..ctrl_shift
        };
        assert!(!is_detach_key(pressed(key::TAB, with_alt)));
        let ctrl = ControlKeys {
            left_ctrl: true,
            ..ControlKeys::default()
        };
        assert!(!is_detach_key(pressed(key::TAB, ctrl)));
        assert!(!is_detach_key(pressed(key::BACK, ctrl_shift)));
    }
}
