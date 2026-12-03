//! A copy with a server's side waits for its plugin's transfer settings (ADR-0037, API 16): F5 / F6 ask
//! the plugin's defaults before the copy dialog opens, "Transfer settings..." its dialog over the
//! settings the copy dialog has; each is a press the program waits for as a panel key is. The copy
//! dialog then comes back with what the plugin answered (Esc: as it was).

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::super::App;
use super::super::dialog::{ConfirmAction, Dialog, FormAction};
use super::super::transfer_dialog::{Operation, settle_dialog};
use super::keys::WaitKind;
use crate::plugin_host::Event;
use crate::plugin_host::getting::SettingsAsk;

impl App {
    /// `dialog` (a copy dialog with a server's side) shown once its plugin answered: its defaults, or
    /// (`ask`) its dialog of them. `show` false: the copy then starts as its button would start it (a
    /// drop without its confirmation). A plugin no longer there: the dialog as it is.
    pub(in crate::app) fn settle_transfer(&mut self, dialog: Dialog, ask: bool, show: bool) {
        let Dialog::Form {
            action:
                FormAction::Transfer {
                    remote: Some(side),
                    operation,
                    ..
                },
            ..
        } = &dialog
        else {
            return self.show_dialog(dialog);
        };
        let moving = *operation == Operation::Move;
        let how = SettingsAsk {
            upload: side.upload,
            moving,
            ask,
        };
        let path = side.path.clone();
        let plugin = path.provider().unwrap_or_default().to_string();
        let serial = self.plugins.key_serial + 1;
        if !(self.plugins.host).transfer_settings(&path, how, side.settings.clone(), serial) {
            return self.show_dialog(dialog);
        }
        let key = KeyEvent::from(KeyCode::F(if moving { 6 } else { 5 }));
        let kind = WaitKind::Settings {
            dialog: Box::new(dialog),
            show,
            ask,
        };
        self.wait_for_plugin(kind, &plugin, self.active, key);
    }

    /// The plugin's transfer settings for the press `serial`: its copy dialog back with them (Esc: as
    /// it was), or started at once; a failure said, the copy not made. The keys held go on.
    pub(super) fn plugin_settled(&mut self, event: Event) {
        let Event::Settled {
            plugin,
            serial,
            result,
        } = event
        else {
            return;
        };
        let Some(wait) = self.take_key_wait(serial) else {
            return;
        };
        let held = wait.held.keys;
        let WaitKind::Settings { dialog, show, ask } = wait.kind else {
            return self.release_plugin_keys(held);
        };
        let mut dialog = *dialog;
        match result {
            Ok(Some(settings)) => settle_dialog(&mut dialog, settings),
            Ok(None) => {}
            Err(error) => {
                // Its dialog of them failed: said, then the copy dialog as it was (U5 review: the
                // target typed and the boxes checked were lost). Its defaults failed: no copy.
                let title = self.plugin_title(&plugin);
                let message = match ask {
                    true => Dialog::Confirm {
                        title,
                        lines: vec![error],
                        buttons: vec![crate::lang::msg!(Ok, "OK").text()],
                        focused: 0,
                        danger: true,
                        action: ConfirmAction::BackToDialog(Box::new(dialog)),
                    },
                    false => Dialog::error(&title, vec![error]),
                };
                self.show_dialog(message);
                return self.release_plugin_keys(held);
            }
        }
        match dialog {
            Dialog::Form {
                form,
                action: action @ FormAction::Transfer { operation, .. },
            } if !show => self.finish_transfer_form(action, &form, Some(operation.button())),
            dialog => self.show_dialog(dialog),
        }
        self.release_plugin_keys(held);
    }
}

#[cfg(test)]
#[path = "settling_tests.rs"]
mod tests;
