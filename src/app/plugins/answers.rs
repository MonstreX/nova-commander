//! The user's answers to the windows a plugin waits for: its message's button or Esc, its input line,
//! its menu's choice (FAR's `Message`, `InputBox`, `Menu` returning to the plugin).

use ratatui::crossterm::event::KeyEvent;

use super::{MenuKind, MenuOutcome, PluginForm, PluginMenu, message};
use crate::app::{App, Overlay};
use crate::plugin_host::windows::Answer;

impl App {
    /// A plugin's message closed by a button (its item) or Esc; a window without buttons by Esc; a
    /// dialog's button or Esc (`plugins::dialog`).
    pub(in crate::app) fn finish_plugin_form(
        &mut self,
        kind: PluginForm,
        form: &crate::app::form::Form,
        item: Option<usize>,
    ) {
        match (kind, item) {
            (PluginForm::Dialog, item) => self.finish_plugin_dialog(form, item),
            (PluginForm::Message { first_button }, Some(item)) => {
                self.answer_plugin(Answer::Button(item.saturating_sub(first_button)));
            }
            (PluginForm::Message { .. }, None) => self.answer_plugin(Answer::Esc),
            // Esc on a plugin's window without buttons reaches the plugin: its call is asked to stop
            // (ADR-0019 §5; FAR's plugins look with `CheckForEsc`).
            (PluginForm::Busy, _) => {
                if let Some(plugin) = self.plugins.busy.take() {
                    self.plugins.host.stop_call(&plugin, self.plugins.busy_call);
                }
            }
            (PluginForm::Input { .. }, None) => self.answer_plugin(Answer::Esc),
            (PluginForm::Input { .. }, Some(item)) if item > message::INPUT_OK => {
                self.answer_plugin(Answer::Esc);
            }
            (
                PluginForm::Input {
                    enable_empty,
                    expand_env,
                },
                Some(_),
            ) => {
                let typed = form.edit_text(message::INPUT_LINE).to_string();
                // FAR's `GetString`: an empty line without `FIB_ENABLEEMPTY` is no answer.
                let answer = if typed.is_empty() && !enable_empty {
                    Answer::Esc
                } else if expand_env {
                    let environment = &self.terminal.environment;
                    let expanded = crate::platform::process::expand_variables(&typed, &|name| {
                        environment.get(name)
                    });
                    Answer::Text(expanded)
                } else {
                    Answer::Text(typed)
                };
                self.answer_plugin(answer);
            }
        }
    }

    /// The keys of a plugin's menu.
    pub(in crate::app) fn handle_plugin_menu_key(
        &mut self,
        mut menu: Box<PluginMenu>,
        key: KeyEvent,
    ) {
        // The program's own menus take the long lines' keys first; a plugin's after its break keys.
        if menu.kind() != MenuKind::Plugin && crate::app::vmenu_keys::shift_key(key, &menu.shift) {
            return self.overlay = Some(Overlay::PluginMenu(menu));
        }
        match menu.kind() {
            MenuKind::Commands | MenuKind::Config => return self.plugin_commands_key(menu, key),
            MenuKind::Tasks => return self.task_list_menu_key(menu, key),
            MenuKind::Processes => return self.process_list_key(menu, key),
            MenuKind::ViewerMode => return self.viewer_mode_key(menu, key),
            MenuKind::CodePages => return self.code_page_menu_key(menu, key),
            MenuKind::Colorer => return self.colorer_menu_key(menu, key),
            MenuKind::FoundAll => return self.found_all_key(menu, key),
            MenuKind::Completion => return self.completion_key(menu, key),
            MenuKind::Plugin => {}
        }
        match menu.handle_key(key) {
            MenuOutcome::Stay => self.overlay = Some(Overlay::PluginMenu(menu)),
            MenuOutcome::Esc => self.answer_plugin(Answer::Esc),
            MenuOutcome::Chosen { item, key } => self.answer_plugin(Answer::Chosen { item, key }),
        }
    }

    /// The user's answer to the window a plugin waits for.
    pub(in crate::app) fn answer_plugin(&mut self, answer: Answer) {
        self.plugins.reply_of = None;
        if let Some(reply) = self.plugins.reply.take() {
            let _ = reply.send(answer);
        }
        // A dialog under the window comes back at once: keys typed next are its.
        self.restore_plugin_dialog();
    }
}
