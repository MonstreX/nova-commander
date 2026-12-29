//! FAR's user screen (ADR-0006, ADR-0044): what is run on it and what is started beside it (the typed line
//! itself is `typed_line`'s). While a command runs its output fills the console and every key goes to it;
//! when it ends the panels come back and are re-read.

use crate::lang::msg;
use crate::platform::files::AsText as _;
use std::path::Path;

use super::dialog::Dialog;
use super::help::topics::Topic;
use super::terminal_keys;
use super::{App, MainView};
use crate::platform;
use crate::platform::process::{ExecuteFailure, ProgramStart};
use crate::terminal::{self, Order, StartMode, UserScreen};
use ratatui::crossterm::event::KeyEvent;

impl App {
    /// The code `exit` asked the program to end with.
    pub fn exit_code(&self) -> i32 {
        self.terminal.environment.exit_code()
    }

    /// FAR's version and copyright at the start (`ShowVersion`): the user screen opened with them, so
    /// Ctrl+O and hidden panels show them above the command line.
    pub fn show_version(&mut self) {
        if let Some(screen) = self.user_screen()
            && let Err(error) = screen.show_text(&super::about::banner())
        {
            self.show_error(msg!(UserCommandLine, "Command line").text(), &error);
        }
    }

    /// Whether the next tick writes to the program's own console: pictures over it go first.
    pub fn is_console_wanted(&self) -> bool {
        (self.terminal.user_screen.as_ref()).is_some_and(UserScreen::is_console_wanted)
    }

    /// Whether the program's own console is a command's now: not to be drawn on, its keys the command's.
    pub fn is_console_given(&self) -> bool {
        (self.terminal.user_screen.as_ref()).is_some_and(UserScreen::is_console_given)
    }

    /// Waits for the command the console was given to, `timeout` at most.
    pub fn wait_for_command(&mut self, timeout: std::time::Duration) {
        if let Some(screen) = &mut self.terminal.user_screen {
            screen.wait(timeout);
        }
    }

    /// Whether the program's own console was written to since the last call: all of it is to be drawn.
    pub fn take_console_written(&mut self) -> bool {
        (self.terminal.user_screen.as_mut()).is_some_and(UserScreen::take_written)
    }

    /// The program ends: the user screen is what its console shows (FAR's `CloseConsole`).
    pub fn close_user_screen(&mut self) -> std::io::Result<()> {
        (self.terminal.user_screen.as_mut()).map_or(Ok(()), UserScreen::close)
    }

    /// The console's title `title` asked for, once.
    pub fn take_user_title(&mut self) -> Option<String> {
        self.terminal.environment.take_title()
    }

    /// The system's environment variables changed (FAR's `update_environment`): with System > "Automatic
    /// update of environment variables" on, the next commands get them (`Environment::reload`).
    pub(super) fn pump_environment(&mut self) -> bool {
        if crate::platform::process::take_environment_change() {
            self.environment_changed();
        }
        false
    }

    pub(super) fn environment_changed(&mut self) {
        if self.prefs.update_environment {
            let fresh = crate::platform::process::system_environment();
            self.terminal.environment.reload(fresh);
        }
    }

    /// The screens are as large as the console: the panels cover them.
    pub fn terminal_size(&self) -> (u16, u16) {
        (self.layout.height.max(1), self.layout.width.max(1))
    }

    /// The user screen, opened on first need (and again after it failed to open).
    fn user_screen(&mut self) -> Option<&mut UserScreen> {
        if self.terminal.user_screen.is_none() {
            let (rows, cols) = self.terminal_size();
            match UserScreen::new(rows, cols) {
                Ok(screen) => self.terminal.user_screen = Some(screen),
                Err(error) => self.show_dialog(Dialog::error(
                    msg!(UserCommandLine, "Command line").text(),
                    vec![
                        msg!(
                            UserCannotOpenConsole,
                            "Cannot open the console for commands: {0}"
                        )
                        .fill(&[&error]),
                    ],
                )),
            }
        }
        let gap = u16::from(self.layout.show_key_bar);
        let screen = self.terminal.user_screen.as_mut()?;
        screen.set_gap(gap);
        Some(screen)
    }

    pub(super) fn resize_terminal(&mut self) {
        let (rows, cols) = self.terminal_size();
        let screen = self.terminal.user_screen.as_mut();
        if let Some(Err(error)) = screen.map(|screen| screen.resize(rows, cols)) {
            self.show_error(msg!(UserTerminal, "Terminal").text(), &error);
        }
        self.resize_detached();
    }

    /// Feeds the user screen's output; when the shown command has ended, the panels come back.
    /// Returns whether anything on screen may have changed.
    pub(super) fn pump_user_screen(&mut self) -> bool {
        let Some(screen) = &mut self.terminal.user_screen else {
            return false;
        };
        let pumped = screen.pump();
        let running = screen.has_command();
        let folder = screen.take_folder();
        let left = screen.take_left();
        let mut changed = match pumped {
            Ok(received) => received,
            Err(error) => {
                self.show_error(msg!(UserCommandLine, "Command line").text(), &error);
                true
            }
        };
        if let Some(folder) = folder {
            changed |= self.follow_shell_folder(&folder);
        }
        if left {
            // A user menu item's next line would not follow the command it waited for.
            self.stop_menu_run();
        }
        if self.layout.main_view == MainView::CommandOutput && !running {
            self.layout.main_view = MainView::Panels;
            self.reread_panels();
            changed = true;
        }
        if self.layout.main_view != MainView::CommandOutput
            && !self.screen_busy()
            && let Some((line, failure)) = self
                .terminal
                .user_screen
                .as_mut()
                .and_then(UserScreen::take_failure)
        {
            self.show_run_failure(&line, failure);
            changed = true;
        }
        changed
    }

    /// far2l's panel after a line of the back shell: in the folder the line ended in (`cd` there), when
    /// it is another than the panel's. Whether it moved.
    fn follow_shell_folder(&mut self, folder: &Path) -> bool {
        if self.command_panel().local_folder() == Some(folder) {
            return false;
        }
        self.change_folder(&folder.text())
    }

    /// FAR's message after `Execute` failed.
    pub(super) fn show_run_failure(&mut self, line: &str, failure: ExecuteFailure) {
        let (title, lines) = match failure {
            ExecuteFailure::CannotExecute {
                interpreter: false,
                error,
            } => (
                msg!(Error, "Error").text(),
                vec![
                    msg!(CannotExecute, "Cannot execute").to_string(),
                    line.to_string(),
                    system_text(&error, line),
                ],
            ),
            ExecuteFailure::CannotExecute {
                interpreter: true,
                error,
            } => (
                msg!(Error, "Error").text(),
                vec![
                    msg!(CannotInvokeComspec, "Cannot invoke command interpreter").to_string(),
                    line.to_string(),
                    msg!(CheckComspecVar, "Check COMSPEC environment variable").to_string(),
                    system_text(&error, line),
                ],
            ),
        };
        self.show_dialog(Dialog::error(title, lines).with_topic(Topic::ErrCannotExecute));
    }

    /// `order` for the user screen; what it runs is shown until it ends. Whether it was taken.
    pub(super) fn give_order(&mut self, mut order: Order) -> bool {
        // The command line's own prompt, a plugin's panel's folder in it too; another folder's as such.
        order.prompt = Some(if order.dir == self.active_folder() {
            self.prompt()
        } else {
            self.prompt_of(&crate::platform::files::path_text(&order.dir))
        });
        let environment = self.terminal.environment.clone();
        let runs = order.command().is_some();
        let Some(screen) = self.user_screen() else {
            return false;
        };
        match screen.give(order, &environment) {
            Ok(()) => {
                if runs {
                    self.layout.main_view = MainView::CommandOutput;
                }
                true
            }
            Err(error) => {
                self.show_error(msg!(UserCommandLine, "Command line").text(), &error);
                false
            }
        }
    }

    /// Shows the prompt line with `line` without running anything (FAR echoes its own commands).
    pub(super) fn show_in_user_screen(&mut self, dir: &Path, line: &str) {
        self.give_order(Order::shown(dir, line));
    }

    /// Runs `line` in `dir`; its output is shown until it ends.
    pub(super) fn run_in_user_screen(&mut self, dir: &Path, line: &str) {
        self.give_order(Order::line(dir, line));
    }

    /// Shift+Enter (FAR): the command line, or with an empty line the program under the cursor, runs
    /// in a console window of its own; the program does not wait for it. Another file or a folder under
    /// the cursor opens with its Windows association (a folder in Explorer).
    pub(super) fn run_in_new_window(&mut self) {
        let mode = StartMode {
            new_window: true,
            ..StartMode::default()
        };
        if let Some(line) = self.take_typed_line() {
            return self.start_typed(&line, mode);
        }
        // FAR: Shift+Enter on ".." opens the current folder, not the parent.
        let panel = self.active_panel();
        if panel.current().is_some_and(|entry| entry.is_parent)
            && let Some(folder) = panel.path.as_local().map(Path::to_path_buf)
        {
            return self.open_by_system(folder, msg!(UserOpen, "Open").text());
        }
        self.classify_current(move |app, path, program| match program {
            Some(ProgramStart::File) => {
                app.start_detached(path.text().into_owned(), StartMode { file: true, ..mode })
            }
            Some(ProgramStart::Line(line)) => app.start_detached(line, mode),
            None => app.open_by_system(path, msg!(UserOpen, "Open").text()),
        });
    }

    /// Ctrl+Alt+Enter (FAR): the command line, or the file under the cursor, with the administrator's
    /// rights; Windows asks, and the program does not wait.
    pub(super) fn run_as_administrator(&mut self) {
        if let Some((line, mode)) = self.administrator_line() {
            return self.start_typed(&line, mode);
        }
        self.classify_current(|app, path, program| {
            let (line, mode) = administrator_file(&path, program);
            app.start_detached(line, mode);
        });
    }

    /// What Ctrl+Alt+Enter starts from the command line.
    fn administrator_line(&mut self) -> Option<(String, StartMode)> {
        let line = self.take_typed_line()?;
        Some((line, administrator_mode()))
    }

    /// The typed line, gone from the command line and kept in the history; `None` when nothing is typed.
    fn take_typed_line(&mut self) -> Option<String> {
        let typed = self.command_line.text().trim().to_string();
        if typed.is_empty() {
            return None;
        }
        self.command_line.take();
        self.push_history(&typed);
        Some(typed)
    }

    /// A typed line started beside the program, read as Enter's is.
    fn start_typed(&mut self, line: &str, mode: StartMode) {
        let dir = self.active_folder();
        self.with_typed_line(line, dir, move |app, dir, typed| {
            let Some(command) = typed.command.clone() else {
                return app.give_order(Order::typed(dir, typed));
            };
            app.start_shown(dir.to_path_buf(), command, typed.shown.as_deref(), mode);
            true
        });
    }

    fn start_detached(&mut self, line: String, mode: StartMode) {
        let shown = terminal::shown_line(&line, mode);
        self.start_shown(self.active_folder(), line, Some(&shown), mode);
    }

    /// Starts `line` beside the UI: looking for the program is disk work, and only a failure comes back.
    /// The user screen shows it as `shown`, as FAR's.
    fn start_shown(
        &mut self,
        dir: std::path::PathBuf,
        line: String,
        shown: Option<&str>,
        mode: StartMode,
    ) {
        if let Some(shown) = shown {
            self.show_in_user_screen(&dir, shown);
        }
        let environment = self.terminal.environment.clone();
        self.wait_for(Vec::new(), move || {
            let started = terminal::start_beside(&dir, &line, mode, &environment);
            Box::new(move |app: &mut App| {
                if let Err(failure) = started {
                    app.show_run_failure(&line, failure);
                }
            })
        });
        self.label_waiting(msg!(UserStartingTheProgram, "Starting the program…").text());
    }

    /// While a command runs every key goes to it (Ctrl+C stops it), as in FAR; FAR's detach key sends
    /// it to the background.
    pub(super) fn handle_command_output_key(&mut self, key: KeyEvent) {
        if super::detached::is_detach_key(key) {
            return self.detach_command();
        }
        let Some(bytes) = terminal_keys::encode(key) else {
            return;
        };
        if let Some(screen) = &mut self.terminal.user_screen
            && let Err(error) = screen.send(&bytes)
        {
            self.show_error(msg!(UserCommandLine, "Command line").text(), &error);
        }
    }

    /// Enter on a file: run programs on the user screen, open other files with their association.
    pub(super) fn open_current_file(&mut self) {
        // A plugin's file it writes out, or one the program copies (a phone's, a server's): its copy
        // first (FAR's `ProcessEnter` with `PluginMode`).
        if self.get_to_open(false) || self.copy_to_open(false) {
            return;
        }
        // The file's association for Enter first (FAR's `ProcessLocalFileTypes`), then a plugin of its
        // masks for a file that is no program (`OpenFilePlugin`).
        if self.open_by_association(super::associations::AssocMode::Execute) {
            return;
        }
        self.classify_current(|app, path, program| {
            if program.is_some() || !app.open_file_by_plugins(false) {
                app.open_classified(path, program);
            }
        });
    }

    /// Enter on a file as it is without associations: a program runs, a document opens.
    pub(super) fn open_without_association(&mut self) {
        self.classify_current(|app, path, program| app.open_classified(path, program));
    }

    /// The file under the cursor told a program or not, then `then` done with what it is. On Linux
    /// that reads the file (far2l's `ExecClassifier`): off the screen's thread, under a waiting window
    /// with Esc (review R1v F2: Enter on a file of a dead NFS mount held the program for ever), once.
    fn classify_current(
        &mut self,
        then: impl FnOnce(&mut App, std::path::PathBuf, Option<ProgramStart>) + Send + 'static,
    ) {
        let Some(path) = self.active_panel().current_path() else {
            return;
        };
        let Some(attributes) = self.active_panel().current().map(|entry| entry.attributes) else {
            return;
        };
        let lines = vec![
            msg!(EditLooking, "Looking at the file").to_string(),
            path.display().to_string(),
        ];
        self.wait_for(lines, move || {
            let program = platform::process::program_start(&path, attributes);
            Box::new(move |app: &mut App| then(app, path, program))
        });
    }

    /// The file `path` run as a program, or opened as a document.
    fn open_classified(&mut self, path: std::path::PathBuf, program: Option<ProgramStart>) {
        let dir = self.active_folder();
        match program {
            Some(ProgramStart::File) => {
                self.give_order(Order::file(&dir, &path));
            }
            Some(ProgramStart::Line(line)) => self.run_in_user_screen(&dir, &line),
            None => self.open_by_system(path, msg!(UserOpen, "Open").text()),
        }
    }

    /// Ctrl+PgDn on a file: its association for the key, else a plugin of its masks (FAR's
    /// `OpenFilePlugin` with `OFP_ALTERNATIVE`: an archive by its contents, S6.1a); nothing more when no
    /// plugin takes it, as in FAR.
    pub(super) fn open_current_file_alt(&mut self) {
        if self.get_to_open(true) || self.copy_to_open(true) {
            return;
        }
        if !self.open_by_association(super::associations::AssocMode::AltExecute) {
            self.open_file_by_plugins(true);
        }
    }
}

/// Ctrl+Alt+Enter's way of starting: with the administrator's rights, the program not waiting.
fn administrator_mode() -> StartMode {
    StartMode {
        run_as: true,
        ..StartMode::default()
    }
}

/// What Ctrl+Alt+Enter starts for the file `path`: its command line, or the file itself (a document
/// too, as FAR's `known` source with the `runas` verb).
fn administrator_file(path: &Path, program: Option<ProgramStart>) -> (String, StartMode) {
    let mode = administrator_mode();
    match program {
        Some(ProgramStart::Line(line)) => (line, mode),
        _ => (path.text().into_owned(), StartMode { file: true, ..mode }),
    }
}

/// The system's text leaves `%1` for the name of what failed.
fn system_text(error: &std::io::Error, line: &str) -> String {
    error.to_string().replace("%1", line)
}

#[cfg(test)]
#[path = "user_screen_link_tests.rs"]
pub(super) mod tests;
