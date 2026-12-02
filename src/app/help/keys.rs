//! The help's keys (FAR's `Help::ProcessKey`): the text scrolled and the links chosen, Enter
//! following one, Alt+F1 / BS back, F1 how to use the help, Shift+F1 the contents, F7 the search,
//! F5 the whole screen and back, Esc / F10 out. Its dialog or message in front takes them first.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::HelpWindow;
use crate::app::dialog::{self, DialogOutcome};
use crate::app::form::FormOutcome;
use crate::app::{App, Overlay};
use crate::help::{CONTENTS, PLUGIN_CONTENTS};

/// FAR's `get_wheel_scroll_lines` with `MsWheelDeltaHelp` 0: the system's three lines.
pub(in crate::app) const WHEEL_LINES: usize = 3;

impl App {
    pub(in crate::app) fn handle_help_key(&mut self, mut window: Box<HelpWindow>, key: KeyEvent) {
        if let Some(mut message) = window.message.take() {
            match dialog::handle_key(&mut message, key, self.clipboard.as_mut()) {
                DialogOutcome::Stay => window.message = Some(message),
                _ if !window.shown => return self.close_help(*window),
                _ => {}
            }
            self.overlay = Some(Overlay::Help(window));
            return;
        }
        if let Some(form) = window.search.take() {
            self.help_search_key(&mut window, form, key);
            self.overlay = Some(Overlay::Help(window));
            return;
        }
        if self.help_window_key(&mut window, key) {
            self.overlay = Some(Overlay::Help(window));
            self.read_help_link();
        } else {
            self.close_help(*window);
        }
    }

    /// A key of the window itself; false when it closes.
    pub(super) fn help_window_key(&mut self, window: &mut HelpWindow, key: KeyEvent) -> bool {
        let shift = key.modifiers == KeyModifiers::SHIFT;
        let alt = key.modifiers == KeyModifiers::ALT;
        let ctrl = key.modifiers == KeyModifiers::CONTROL;
        let body = window.body_height().max(1);
        match key.code {
            KeyCode::Esc | KeyCode::F(10) => return false,
            KeyCode::F(5) => {
                window.full_screen = !window.full_screen;
                self.prefs.dialogs.help_full_screen = window.full_screen;
                window.fit(self.screen_size());
                window.keep_visible(false);
            }
            KeyCode::Home => window.scroll_to(0, false),
            KeyCode::PageUp if ctrl => window.scroll_to(0, false),
            KeyCode::End => window.scroll_to(usize::MAX, true),
            KeyCode::PageDown if ctrl => window.scroll_to(usize::MAX, true),
            KeyCode::Up if window.place.top > 0 => window.scroll_to(window.place.top - 1, true),
            KeyCode::Up | KeyCode::Left | KeyCode::BackTab => window.step_link(false),
            KeyCode::Tab if shift => window.step_link(false),
            KeyCode::Down if window.place.top < window.max_top() => {
                window.scroll_to(window.place.top + 1, false);
            }
            KeyCode::Down | KeyCode::Right | KeyCode::Tab => window.step_link(true),
            KeyCode::PageUp => window.scroll_to(window.place.top.saturating_sub(body - 1), false),
            KeyCode::PageDown => {
                let top = (window.place.top + body - 1).min(window.max_top());
                match top == window.place.top {
                    true => window.scroll_to(usize::MAX, true),
                    false => window.scroll_to(top, false),
                }
            }
            KeyCode::F(1) if shift => {
                if !window.showing(CONTENTS) {
                    window.open_topic(window.place.folder.clone(), CONTENTS);
                }
            }
            // FAR's Shift+F2: the plugins' help (`__PluginContents__`).
            KeyCode::F(2) if shift => {
                if !window.showing(PLUGIN_CONTENTS) {
                    window.open_topic(self.program_folder(), PLUGIN_CONTENTS);
                }
            }
            KeyCode::F(1) if alt => return window.back(),
            KeyCode::Backspace => return window.back(),
            KeyCode::F(1) => Self::help_on_help(window, &self.program_folder()),
            // FAR's `KEY_F7`: not again over its own results (`FoundContents`, review R1v D7).
            KeyCode::F(7) if window.place.found.is_none() => {
                let mut form = super::search::form(&self.remembered.help_search);
                self.give_histories(&mut form);
                window.search = Some(form);
            }
            KeyCode::Enter => self.follow_help_link(window),
            _ => {}
        }
        true
    }

    /// Enter: the link chosen, unless it is the topic shown.
    pub(super) fn follow_help_link(&self, window: &mut HelpWindow) {
        let Some(link) = (window.place.selected).and_then(|at| window.links.get(at)) else {
            return;
        };
        if !window.showing(&link.topic) {
            let topic = link.topic.clone();
            let program = self.program_folder();
            // Another help file of the user's: read first off the screen's thread (review R1v B2).
            match window.link_to_read(&topic, &program) {
                true => window.read_first = Some(topic),
                false => window.jump(&topic, &program),
            }
        }
    }

    /// F7's dialog: "Find" shows the topics found, its parameters kept for the next one.
    fn help_search_key(
        &mut self,
        window: &mut HelpWindow,
        mut form: crate::app::form::Form,
        key: KeyEvent,
    ) {
        let outcome = form.handle_key(key, self.clipboard.as_mut());
        super::search::follow(&mut form);
        match outcome {
            FormOutcome::Stay => window.search = Some(form),
            FormOutcome::Cancel => self.keep_form_histories(&mut form, false),
            FormOutcome::Button(button) => {
                let find = button == super::search::FIND;
                self.keep_form_histories(&mut form, find);
                if !find {
                    return;
                }
                let params = super::search::read(&form, &self.remembered.help_search);
                self.remembered.help_search = params.clone();
                if let Some(error) = super::search::error(&params) {
                    window.message = Some(dialog::Dialog::error(
                        crate::lang::msg!(HelpTitle, "Help").text(),
                        vec![error],
                    ));
                } else if !params.text.is_empty() {
                    window.show_found(&params);
                }
            }
        }
    }

    /// The screen's size, the help laid out in it.
    pub(in crate::app) fn screen_size(&self) -> (u16, u16) {
        (self.layout.width, self.layout.height)
    }
}
