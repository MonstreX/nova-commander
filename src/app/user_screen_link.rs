//! The command line and FAR's user screen (ADR-0006): Enter runs the line as a process of its own in
//! the active panel's folder; `cd`, a drive and `set` are carried out by the program and only shown.
//! While a command runs its output fills the console and every key goes to it; when it ends the
//! panels come back and are re-read.

use crate::lang::msg;
use crate::platform::files::AsText as _;
use std::path::Path;

use super::dialog::Dialog;
use super::help::topics::Topic;
use super::terminal_keys;
use super::{App, MainView};
use crate::platform;
use crate::platform::process::{ExecuteFailure, ProgramStart};
use crate::terminal::{self, Builtin, StartMode, UserScreen};
use ratatui::crossterm::event::KeyEvent;

impl App {
    /// The code `exit` asked the program to end with.
    pub fn exit_code(&self) -> i32 {
        self.terminal.environment.exit_code()
    }

    /// FAR's version and copyright at the start (`ShowVersion`): the user screen opened with them, so
    /// Ctrl+O and hidden panels show them above the command line.
    pub fn show_version(&mut self) {
        if let Some(screen) = self.user_screen() {
            // Only the screen's own parser takes them: nothing is sent to the console that could fail.
            let _ = screen.show_text(&super::about::banner());
        }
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
    pub(super) fn terminal_size(&self) -> (u16, u16) {
        (self.layout.height.max(1), self.layout.width.max(1))
    }

    /// The guest shell leaves the top and the bottom row to the program (`ui::guest_frame`).
    pub(super) fn guest_size(&self) -> (u16, u16) {
        (
            self.layout.height.saturating_sub(2).max(1),
            self.layout.width.max(1),
        )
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
        let (guest_rows, guest_cols) = self.guest_size();
        let results = [
            self.terminal
                .user_screen
                .as_mut()
                .map(|screen| screen.resize(rows, cols)),
            self.terminal
                .guest
                .as_mut()
                .map(|guest| guest.resize(guest_rows, guest_cols)),
        ];
        if let Some(error) = results.into_iter().flatten().find_map(Result::err) {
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
            ExecuteFailure::FolderRefused => (
                msg!(UserCommandLine, "Command line").text(),
                vec![platform::process::INTERPRETER_FOLDER_REFUSAL.to_string()],
            ),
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

    /// Enter on the command line (FAR's `CommandLine::ExecString`). An empty line only shows the
    /// prompt, as FAR scrolls the user screen.
    pub(super) fn run_command_line(&mut self) {
        let text = self.command_line.take();
        let line = text.trim();
        let dir = self.active_folder();
        if line.is_empty() {
            self.show_in_user_screen(&dir, "");
            return;
        }
        self.push_history(line);
        // FAR's `ProcessCommandLine`, before the system's own commands (`ProcessOSCommands`).
        if self.plugin_command_line(line, &dir) {
            return;
        }
        #[cfg(test)]
        self.terminal.environment.note_ran(line);
        match terminal::parse_builtin(line) {
            Some(builtin) => self.carry_out(builtin, &dir, line),
            None => self.run_in_user_screen(&dir, line),
        }
    }

    /// A command the program carries out itself (FAR's `ProcessOSCommands`); only its line is shown.
    pub(super) fn carry_out(&mut self, builtin: Builtin, dir: &Path, line: &str) {
        if let Builtin::Exit(code) = builtin {
            // FAR ends at once; running tasks are not dropped without a word.
            if self.tasks.active() > 0 || self.detached_running() > 0 {
                self.ask_quit();
                self.terminal.environment.ask_exit_code(code);
            } else {
                self.terminal.environment.set_exit_code(code);
                self.finish_quit();
            }
            return;
        }
        self.show_in_user_screen(dir, line);
        match builtin {
            Builtin::ChangeDir(target) => {
                self.change_folder(&target);
            }
            Builtin::SetVariable { name, value } => self.terminal.environment.set(&name, &value),
            Builtin::PushDir(target) => {
                let current = self.command_panel().path.to_string();
                let pushed = match target {
                    None => Some(current),
                    // A folder read in the background is remembered once it is entered.
                    Some(target) if self.change_folder(&target) => {
                        let side = self.command_side().index();
                        self.panels[side].push_when_entered(current)
                    }
                    Some(_) => None,
                };
                if let Some(folder) = pushed {
                    self.terminal.environment.push_dir(&folder);
                }
            }
            Builtin::PopDir => {
                if let Some(folder) = self.terminal.environment.pop_dir() {
                    self.change_folder(&folder);
                }
            }
            Builtin::ClearDirs => self.terminal.environment.clear_dirs(),
            Builtin::SetTitle(title) => self.terminal.environment.set_title(title),
            Builtin::Exit(_) => {}
        }
    }

    /// FAR's `IntChDir`, on the panel commands act on; false when it failed.
    fn change_folder(&mut self, target: &str) -> bool {
        if let Some(root) = crate::platform::files::paths::bare_drive_root(target) {
            self.change_to_drive(&root.text());
            return true;
        }
        let panel = &mut self.panels[self.command_side().index()];
        let path = super::typed_local::resolve_typed(&panel.path, target.trim().trim_matches('"'));
        match panel.change_dir(&path, None) {
            Ok(_) => true,
            Err(error) => {
                self.show_error(
                    msg!(DriveChangeDirectory, "Change directory").text(),
                    &error,
                );
                false
            }
        }
    }

    /// Shows the prompt line with `line` without running anything (FAR echoes its own commands).
    pub(super) fn show_in_user_screen(&mut self, dir: &Path, line: &str) {
        let Some(screen) = self.user_screen() else {
            return;
        };
        if let Err(error) = screen.show(dir, line) {
            self.show_error(msg!(UserCommandLine, "Command line").text(), &error);
        }
    }

    /// Runs `line` in `dir`; its output is shown until it ends.
    pub(super) fn run_in_user_screen(&mut self, dir: &Path, line: &str) {
        let _ = self.started_in_user_screen(dir, line);
    }

    /// As [`Self::run_in_user_screen`]: whether it started.
    pub(super) fn started_in_user_screen(&mut self, dir: &Path, line: &str) -> bool {
        let environment = self.terminal.environment.clone();
        let Some(screen) = self.user_screen() else {
            return false;
        };
        match screen.run(dir, line, &environment) {
            Ok(()) => {
                self.layout.main_view = MainView::CommandOutput;
                true
            }
            Err(error) => {
                self.show_error(msg!(UserCommandLine, "Command line").text(), &error);
                false
            }
        }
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
            return self.start_detached(line, mode);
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
            return self.start_detached(line, mode);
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

    /// Starts `line` beside the UI: looking for the program is disk work, and only a failure comes back.
    fn start_detached(&mut self, line: String, mode: StartMode) {
        let dir = self.active_folder();
        let environment = self.terminal.environment.clone();
        self.wait_for(Vec::new(), move || {
            let ended = terminal::detached_runner(&dir, &line, mode, &environment)
                .and_then(|mut runner| runner.status());
            Box::new(move |app: &mut App| match ended {
                Ok(status) => {
                    let code = status.code().map_or(0, i32::cast_unsigned);
                    if let Some(failure) = terminal::runner_failure(code) {
                        app.show_run_failure(&line, failure);
                    }
                }
                Err(error) => app.show_error(
                    msg!(UserRunInANewWindow, "Run in a new window").text(),
                    &error,
                ),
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
            Some(ProgramStart::File) => self.run_file_in_user_screen(&dir, &path),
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

    fn run_file_in_user_screen(&mut self, dir: &Path, path: &Path) {
        let environment = self.terminal.environment.clone();
        let Some(screen) = self.user_screen() else {
            return;
        };
        match screen.run_file(dir, path, &environment) {
            Ok(()) => self.layout.main_view = MainView::CommandOutput,
            Err(error) => self.show_error(msg!(UserCommandLine, "Command line").text(), &error),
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
