//! Enter on the command line (FAR's `CommandLine::ExecString`; ADR-0006, ADR-0044): what the typed line
//! comes to, the plugin of its prefix, the commands the program carries out itself (`ProcessOSCommands`),
//! and the user screen for the rest. A user menu's lines go the same way.

use std::path::{Path, PathBuf};

use super::App;
use crate::lang::msg;
use crate::platform::files::{AsText as _, exists_like};
use crate::platform::process::{COMMANDS_IN_SHELL, expand_alias};
use crate::terminal::{self, Builtin, Order, TypedLine, Work};

impl App {
    /// Enter on the command line. An empty line only shows the prompt, as FAR scrolls the user screen.
    pub(super) fn run_command_line(&mut self) {
        let text = self.command_line.take();
        let line = text.trim();
        let dir = self.active_folder();
        if line.is_empty() {
            self.show_in_user_screen(&dir, "");
            return;
        }
        self.push_history(line);
        self.with_typed_line(line, dir, |app, dir, typed| {
            app.run_typed_line(dir, typed, true)
        });
    }

    /// `line` read as FAR reads it, then `then`, whose answer it gives. A name a condition asks for is
    /// looked for beside the UI, its disk may be slow: `then` comes later, and the answer is true. A shell
    /// that keeps the command line reads its lines itself.
    pub(super) fn with_typed_line(
        &mut self,
        line: &str,
        dir: PathBuf,
        then: impl FnOnce(&mut Self, &Path, TypedLine) -> bool + Send + 'static,
    ) -> bool {
        if COMMANDS_IN_SHELL {
            return then(self, &dir, TypedLine::plain(line));
        }
        let prepared = terminal::prepare_line(line, &expand_alias);
        if !prepared.has_condition() {
            let typed = prepared.decide(&|_| false, &|_| false);
            return then(self, &dir, typed);
        }
        let environment = self.terminal.environment.clone();
        let lines = vec![
            msg!(EditLooking, "Looking at the file").to_string(),
            line.to_string(),
        ];
        self.wait_for(lines, move || {
            let typed = prepared.decide(
                &|name| exists_like(&dir.join(environment.expand(name))),
                &|name| environment.get(name).is_some(),
            );
            Box::new(move |app: &mut Self| {
                then(app, &dir, typed);
            })
        });
        true
    }

    /// Carries `typed` out in `dir`, the plugins asked first with `plugins`; whether it was carried out or
    /// started.
    pub(super) fn run_typed_line(&mut self, dir: &Path, typed: TypedLine, plugins: bool) -> bool {
        let Some(line) = typed.command.clone() else {
            return self.give_order(Order::typed(dir, typed));
        };
        // FAR's `ProcessCommandLine`, before the system's own commands (`ProcessOSCommands`).
        if plugins && self.plugin_command_line(&line, typed.shown.as_deref(), dir) {
            return true;
        }
        #[cfg(test)]
        self.terminal.environment.note_ran(&line);
        match terminal::parse_builtin(&line) {
            Some(builtin) => {
                self.carry_out(builtin, dir, typed.shown);
                true
            }
            None => self.give_order(Order::typed(dir, typed)),
        }
    }

    /// A command the program carries out itself; its line is only `shown`.
    fn carry_out(&mut self, builtin: Builtin, dir: &Path, shown: Option<String>) {
        let work = match &builtin {
            Builtin::Exit(code) => return self.exit_with(*code),
            Builtin::ClearScreen => Work::Clear,
            Builtin::ShowVariables(start) => Work::List(self.terminal.environment.list(start)),
            _ => Work::Nothing,
        };
        // FAR's `Activator(NoWait)`: what puts nothing on the screen touches it only for its line.
        if shown.is_some() || work != Work::Nothing {
            self.give_order(Order {
                dir: dir.to_path_buf(),
                prompt: None,
                shown,
                work,
            });
        }
        match builtin {
            Builtin::ChangeDir(target) => {
                let target = self.typed_folder(&target);
                self.change_folder(&target);
            }
            Builtin::SetVariable { name, value } => self.terminal.environment.set(&name, &value),
            Builtin::PushDir(target) => self.push_folder(target),
            Builtin::PopDir => {
                if let Some(folder) = self.terminal.environment.pop_dir() {
                    self.change_folder(&folder);
                }
            }
            Builtin::ClearDirs => self.terminal.environment.clear_dirs(),
            Builtin::SetTitle(title) => self.terminal.environment.set_title(title),
            Builtin::Exit(_) | Builtin::ClearScreen | Builtin::ShowVariables(_) => {}
        }
    }

    /// FAR ends at once; running tasks are not dropped without a word.
    fn exit_with(&mut self, code: i32) {
        if self.tasks.active() > 0 || self.detached_running() > 0 {
            self.ask_quit();
            self.terminal.environment.ask_exit_code(code);
        } else {
            self.terminal.environment.set_exit_code(code);
            self.finish_quit();
        }
    }

    fn push_folder(&mut self, target: Option<String>) {
        let current = self.command_panel().path.to_string();
        let pushed = match target {
            None => Some(current),
            // A folder read in the background is remembered once it is entered.
            Some(target) if self.change_folder(&self.typed_folder(&target)) => {
                let side = self.command_side().index();
                self.panels[side].push_when_entered(current)
            }
            Some(_) => None,
        };
        if let Some(folder) = pushed {
            self.terminal.environment.push_dir(&folder);
        }
    }

    /// A folder as `cd` and `pushd` take it (FAR's `IntChDir`): its variables put in, `~` the home folder
    /// of the settings where the panel has nothing of that name; not on a plugin's panel.
    fn typed_folder(&self, target: &str) -> String {
        let environment = &self.terminal.environment;
        let target = environment.expand(target);
        let target = target.trim().trim_matches('"');
        let settings = &self.config.command_line;
        let panel = self.command_panel();
        let home = target.strip_prefix('~').filter(|rest| {
            if rest.is_empty() {
                !panel.entries.iter().any(|entry| entry.name == "~")
            } else {
                rest.starts_with(['\\', '/'])
            }
        });
        let on = settings.use_home_folder && !settings.home_folder.is_empty();
        match home {
            Some(rest) if on && !self.plugins.host.is_plugin_panel(&panel.path) => {
                environment.expand(&format!("{}{rest}", settings.home_folder))
            }
            _ => target.to_string(),
        }
    }

    /// FAR's `IntChDir`, on the panel commands act on; false when it failed.
    pub(super) fn change_folder(&mut self, target: &str) -> bool {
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
}

#[cfg(all(test, windows))]
#[path = "typed_line_tests.rs"]
mod tests;
