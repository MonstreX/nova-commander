//! What a plugin asks of the program beyond its panels (API 3, P6.0e; FAR's `AdvControl`,
//! `FileFilterControl`, `CopyToClipboard`, `ShowHelp`): keys done as typed once its call has returned,
//! the screen's size, a panel's filter, the clipboard, its help, a command run as the command line runs
//! it, and the call back on its thread a worker of its asked for (`synchro`).

use std::time::SystemTime;

use ratatui::crossterm::event::KeyEvent;

use super::panel_control::PanelAsk;
use crate::app::{App, Overlay};
use crate::plugin_host::panel_requests::{PanelAnswer, PanelRequest};

impl App {
    /// The answer to a request of the program's, not of a panel's (none for a panel's).
    pub(super) fn program_answer(&mut self, ask: &PanelAsk) -> Option<PanelAnswer> {
        let done = |ok: bool| Some(PanelAnswer::Done(ok));
        match &ask.request {
            PanelRequest::PostKeys(names) => done(self.post_keys(&ask.plugin, names)),
            PanelRequest::Screen => Some(PanelAnswer::Screen {
                columns: self.layout.width,
                rows: self.layout.height,
            }),
            PanelRequest::Filter { entries, .. } => {
                let filter = &self.panels[ask.side.index()].filter;
                let now = SystemTime::now();
                let matches = (entries.iter())
                    .map(|entry| filter.takes(entry, now))
                    .collect();
                Some(PanelAnswer::Matches(matches))
            }
            PanelRequest::Clipboard(text) => done(self.clipboard.set_text(text).is_ok()),
            PanelRequest::ClipboardPicture(picture) => {
                let (width, height) = (picture.width, picture.height);
                let put = self
                    .clipboard
                    .set_picture(width, height, &picture.rgba, &picture.png);
                done(put.is_ok())
            }
            PanelRequest::Paste => match self.clipboard.text() {
                Ok(text) => Some(PanelAnswer::Text(text.unwrap_or_default())),
                Err(_) => done(false),
            },
            PanelRequest::Plugins(action, text) => {
                let (action, text) = (*action, text.clone());
                done(self.plugins_control(&ask.plugin, action, &text))
            }
            PanelRequest::Confirmation(name) => {
                Some(PanelAnswer::Confirms(self.confirmation(name)))
            }
            PanelRequest::MatchMasks { masks, name } => Some(PanelAnswer::Confirms(
                self.file_mask(masks).map(|mask| mask.matches(name)),
            )),
            PanelRequest::GenerateName { name, mask, part } => {
                Some(PanelAnswer::Text(generated_name(name, mask, *part)))
            }
            // Started only with no other work waited for (it waits for its target's volumes): kept until
            // then (R7 review B2: a second wait took the first one's place, a debug build panicked).
            PanelRequest::Transfer(_) if self.waiting.is_some() => None,
            PanelRequest::Transfer(transfer) => done(self.plugin_transfer(&ask.plugin, transfer)),
            PanelRequest::File { name, .. } => Some(PanelAnswer::File(self.window_file(
                &ask.plugin,
                ask.side,
                name,
            ))),
            PanelRequest::State(_)
            | PanelRequest::Items { .. }
            | PanelRequest::Do(..)
            | PanelRequest::Help(_) => None,
        }
    }

    /// FAR's `ShowHelp` with `FHELP_SELFHELP`: the help at `link` (the host made the plugin's topic a
    /// link into its file) over what is in front, the plugin's call waiting until it closes, as FAR's
    /// modal help window: answered then, true when the topic was shown.
    pub(super) fn plugin_help(&mut self, ask: &mut PanelAsk, link: &str) -> Option<PanelAnswer> {
        if let Some((shown, asked)) = ask.help_shown {
            return (!self.plugin_help_up(asked)).then_some(PanelAnswer::Done(shown));
        }
        // A help file of the user's (HlfViewer's) read first off the screen's thread, under a waiting
        // window (review R1v B2); Esc there answers that nothing was shown.
        if self.is_waiting() {
            return None;
        }
        if let Some(place) = self.help_to_read(link) {
            if ask.help_read {
                return Some(PanelAnswer::Done(false));
            }
            ask.help_read = true;
            self.read_help_file(place, None);
            return None;
        }
        static ASKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let asked = ASKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.open_help(link);
        let shown = match &mut self.overlay {
            Some(Overlay::Help(window)) => {
                window.for_plugin = Some(asked);
                window.message.is_none()
            }
            _ => false,
        };
        ask.help_shown = Some((shown, asked));
        None
    }

    /// The folder of the loaded plugin `name` (any case).
    pub(in crate::app) fn plugin_place(&self, name: &str) -> Option<std::path::PathBuf> {
        (self.plugins.host.plugins.iter())
            .find(|plugin| plugin.name.eq_ignore_ascii_case(name))
            .map(|plugin| plugin.place.clone())
    }

    /// FAR's `FSSF_CONFIRMATIONS` by its names (any case): whether the program asks before the work;
    /// none for a name it does not know.
    pub(super) fn confirmation(&self, name: &str) -> Option<bool> {
        let prefs = &self.prefs;
        let delete = &self.config.delete_settings;
        Some(match name.to_ascii_lowercase().as_str() {
            "delete" => delete.confirm,
            "deletefolder" => delete.confirm_folders,
            "ro" => delete.confirm_read_only,
            "copy" => prefs.confirm.copy,
            "move" => prefs.confirm.move_,
            "drag" => prefs.confirm.drag,
            "esc" => prefs.confirm_interrupt,
            "exit" => prefs.confirm_exit,
            "historyclear" => prefs.confirm_history_clear,
            "allowreedit" => prefs.confirm_reedit,
            "removeconnection" => prefs.confirm_connection,
            _ => return None,
        })
    }

    /// The keys `plugin` named in `names` (separated by spaces) kept to be done as typed once its call has
    /// ended; false when a name is no key (none kept).
    fn post_keys(&mut self, plugin: &str, names: &str) -> bool {
        let keys: Option<Vec<KeyEvent>> = (names.split_whitespace())
            .map(|name| super::menu::parse(name).map(super::menu::BreakKey::event))
            .collect();
        let Some(keys) = keys else {
            return false;
        };
        let posted = keys.into_iter().map(|key| (plugin.to_string(), key));
        self.plugins.posted_keys.extend(posted);
        true
    }

    /// The keys plugins posted, done as typed in their order once the call of the plugin that posted each
    /// has ended and its answer is taken (FAR's synchronous call leaves them in the console's queue): a
    /// posted Esc is never the user's Esc on that call.
    pub(super) fn do_posted_keys(&mut self) -> bool {
        let mut any = false;
        while let Some((plugin, key)) = self.plugins.posted_keys.front().cloned() {
            if self.plugins.host.in_call(&plugin) || self.plugin_key_waits_for(&plugin) {
                break;
            }
            self.plugins.posted_keys.pop_front();
            self.dispatch_key(key);
            any = true;
        }
        any
    }

    /// A plugin's command run as the command line runs it (FAR's farcmds on the user screen), the line
    /// the user typed left as it is; not a plugin's prefix again.
    pub(super) fn run_command_for_plugin(&mut self, line: &str) -> bool {
        self.run_menu_line_in(line, None, false)
    }
}

/// FAR's `PN_GENERATENAME`: `name` by `mask` as the copy to a mask makes it; with `part` (a byte
/// count at a character's start inside the name) only that much of it, the rest kept after.
fn generated_name(name: &str, mask: &str, part: Option<usize>) -> String {
    let cut = part.filter(|&at| at > 0 && at < name.len() && name.is_char_boundary(at));
    let (made, rest) = name.split_at(cut.unwrap_or(name.len()));
    convert_wildcards(made, mask) + rest
}

/// FAR's `ConvertWildcards`: a mask whose name has no `*` or `?` is the name itself; else the mask's
/// name part makes the name's (`name_by_mask`), behind the mask's folder or, when it has none, the
/// name's.
fn convert_wildcards(name: &str, mask: &str) -> String {
    // FAR's `PointToName`: after the last separator (both slashes on Windows, `/` elsewhere).
    let name_start = |text: &str| text.rfind(std::path::is_separator).map_or(0, |at| at + 1);
    let mask_name = name_start(mask);
    let wild = &mask[mask_name..];
    if !wild.contains(['*', '?']) {
        return mask.to_string();
    }
    let source_name = name_start(name);
    let folder = match mask_name {
        0 => &name[..source_name],
        _ => &mask[..mask_name],
    };
    folder.to_string() + &crate::jobs::transfer::name_by_mask(&name[source_name..], wild)
}

#[cfg(test)]
#[path = "program_asks_tests.rs"]
mod tests;
