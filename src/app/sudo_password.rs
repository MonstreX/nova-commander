//! `sudo`'s password for the helper (Linux, ADR-0007; far2l's askpass screen, `SudoAskpassImpl`: the
//! behaviour): "Operation requires privileges elevation", `sudo`'s own prompt and far2l's "Enter sudo
//! password", the password shown as `*`; OK gives it to `sudo`, Cancel or Esc refuses (the helper then
//! does not start and the operation goes on as without it). A wrong password is asked again, as `sudo`
//! asks its askpass again. A dialog of the program's own over what is in front, which comes back after.

use crate::lang::{Msg, msg};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::app::dialog::{Dialog, FormAction};
use crate::app::form::{Control, Form, Item};
use crate::app::line_input::LineInput;
use crate::app::{App, Overlay};
use crate::platform::elevation::PasswordAsker;

/// far2l's `SudoTitle`.
const TITLE: Msg = msg!(
    TrOperationRequiresPrivilegesElevation,
    "Operation requires privileges elevation"
);
/// far2l's `SudoPrompt`.
const PROMPT: Msg = msg!(TrEnterSudoPassword, "Enter sudo password");
const PASSWORD: usize = 2;
const OK: usize = 4;
/// How long a question waits for the user (`sudo`'s own `passwd_timeout` is five minutes).
const ANSWER_WAIT: Duration = Duration::from_secs(300);

/// One question of `sudo`'s askpass: its prompt and where its answer goes.
struct Asked {
    prompt: String,
    reply: Sender<Option<String>>,
}

/// The questions waiting for the screen, the one shown and what it stands over.
pub struct SudoPasswords {
    sender: Sender<Asked>,
    asked: Receiver<Asked>,
    answering: Option<Sender<Option<String>>>,
    behind: Option<Overlay>,
}

impl Default for SudoPasswords {
    fn default() -> Self {
        let (sender, asked) = channel();
        Self {
            sender,
            asked,
            answering: None,
            behind: None,
        }
    }
}

impl SudoPasswords {
    /// What the platform asks with (on the askpass's thread): the prompt sent to the screen's thread,
    /// the answer waited for; none when the program has stopped listening.
    fn asker(&self) -> Arc<PasswordAsker> {
        let sender = Mutex::new(self.sender.clone());
        Arc::new(move |prompt: &str| {
            let (reply, answer) = channel();
            let asked = Asked {
                prompt: prompt.to_string(),
                reply,
            };
            (sender.lock().unwrap_or_else(PoisonError::into_inner))
                .send(asked)
                .ok()?;
            answer.recv_timeout(ANSWER_WAIT).ok().flatten()
        })
    }
}

/// The dialog: the title, `sudo`'s prompt, far2l's line, the password, OK and Cancel.
pub fn form(prompt: &str) -> Form {
    let button = |label: &str, default| {
        Item::new(
            0,
            6,
            Control::Button {
                label: label.to_string(),
                default,
            },
        )
    };
    let mut password = Item::new(5, 4, Control::Edit(LineInput::default())).password();
    password.width = 50;
    let items = vec![
        Item::new(5, 2, Control::Label(prompt.trim().to_string())),
        Item::new(5, 3, Control::Label(PROMPT.to_string())),
        password,
        Item::new(0, 5, Control::Separator),
        button(msg!(Ok, "OK").text(), true),
        button(msg!(Cancel, "Cancel").text(), false),
    ];
    Form::new(TITLE.text(), 60, 9, items).warning()
}

impl App {
    /// The program answers `sudo`'s askpass from now on (main's start; tests never start `sudo`).
    pub fn listen_for_sudo_passwords(&self) {
        crate::platform::elevation::set_password_asker(self.work.sudo.asker());
    }

    /// Whether the password dialog is in front, waited for - the help over it seen through (review R1v
    /// B1: F1 there cancelled the elevation, and OK after the help sent the password nowhere).
    pub(in crate::app) fn sudo_password_in_front(&self) -> bool {
        self.work.sudo.answering.is_some()
            && matches!(
                self.behind_help(),
                Some(Overlay::Dialog(Dialog::Form {
                    action: FormAction::SudoPassword,
                    ..
                }))
            )
    }

    /// A question of the askpass shown once none is: over what is in front. One whose dialog another
    /// window took the place of is answered as cancelled (review of S7.6k: else no question again).
    pub(in crate::app) fn pump_sudo_password(&mut self) -> bool {
        if self.work.sudo.answering.is_some() {
            if self.sudo_password_in_front() {
                return false;
            }
            if let Some(reply) = self.work.sudo.answering.take() {
                let _ = reply.send(None);
            }
            self.work.sudo.behind = None;
        }
        let Ok(asked) = self.work.sudo.asked.try_recv() else {
            return false;
        };
        self.work.sudo.behind = self.overlay.take();
        self.work.sudo.answering = Some(asked.reply);
        self.show_dialog(Dialog::Form {
            form: form(&asked.prompt),
            action: FormAction::SudoPassword,
        });
        true
    }

    /// OK: the password to `sudo`; else none. What it stood over comes back.
    pub(in crate::app) fn finish_sudo_password(&mut self, form: &Form, button: Option<usize>) {
        let password = (button == Some(OK)).then(|| form.edit_text(PASSWORD).to_string());
        if let Some(reply) = self.work.sudo.answering.take() {
            let _ = reply.send(password);
        }
        if self.overlay.is_none() {
            self.overlay = self.work.sudo.behind.take();
        }
    }
}

#[cfg(test)]
#[path = "sudo_password_tests.rs"]
mod tests;
