//! The viewer's input: the keys' moves of text, hex and dump (`Viewer::ProcessKey`), Shift+F4's
//! "View mode" menu and the mouse's wheel.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::MODES;
use crate::app::console_input::{Mouse, MouseAction};
use crate::app::plugins::MenuOutcome;
use crate::app::{App, Overlay, PluginMenu, Screen};
use crate::editor::view::{Mode, Move};
use crate::lang::msg;

/// FAR's Ctrl+Left / Ctrl+Right in text mode: twenty columns.
const COLUMNS: usize = 20;

impl App {
    /// Shift+F4: FAR's "View mode" menu (`MViewMode`: Text, Hex, Dump; `VMENU_WRAPMODE`,
    /// `VMENU_AUTOHIGHLIGHT`), its cursor on the mode shown, at most the screen's rows less four.
    pub(in crate::app) fn show_viewer_mode_menu(&mut self, mode: Mode) {
        use crate::plugin_host::windows::{MenuLine, MenuRequest};
        let lines = [
            msg!(ViewF4Text, "Text").text(),
            msg!(ViewF4, "Hex").text(),
            msg!(ViewF4Dump, "Dump").text(),
        ]
        .map(|text| MenuLine {
            text: text.to_string(),
            ..MenuLine::default()
        });
        let request = MenuRequest {
            title: msg!(ViewMode, "View mode").to_string(),
            lines: lines.to_vec(),
            selected: MODES.iter().position(|it| *it == mode).unwrap_or(0),
            auto_hotkeys: true,
            wrap: true,
            max_height: Some(usize::from(self.layout.height).saturating_sub(4)),
            ..MenuRequest::default()
        };
        let mut menu = PluginMenu::new(request);
        menu.viewer_mode = true;
        self.overlay = Some(Overlay::PluginMenu(Box::new(menu)));
    }

    /// A key in "View mode": the mode chosen goes to the viewer.
    pub(in crate::app) fn viewer_mode_key(&mut self, mut menu: Box<PluginMenu>, key: KeyEvent) {
        match menu.handle_key(key) {
            MenuOutcome::Stay => self.overlay = Some(Overlay::PluginMenu(menu)),
            MenuOutcome::Esc => {}
            MenuOutcome::Chosen { item, .. } => {
                if let (Some(mode), Screen::Viewer(viewer)) =
                    (item.and_then(|item| MODES.get(item)), &mut self.screen)
                {
                    viewer.choose_mode(*mode);
                }
            }
        }
    }

    /// The mouse in the viewer: the wheel (FAR's `KEY_MSWHEEL_*`: the system's lines or characters a
    /// notch, one with Alt); the rest of it does nothing there yet. True when the screen changed.
    pub(in crate::app) fn viewer_mouse(&mut self, mouse: &Mouse) -> bool {
        if !self.mouse.enabled || self.overlay.is_some() || self.shown_task.is_some() {
            return false;
        }
        let Screen::Viewer(viewer) = &mut self.screen else {
            return false;
        };
        let (notches, horizontal) = match mouse.action {
            MouseAction::Wheel(notches) => (notches, false),
            MouseAction::HorizontalWheel(notches) => (notches, true),
            _ => return false,
        };
        let each = match (mouse.modifiers, horizontal) {
            (KeyModifiers::NONE, false) => crate::platform::input::wheel_scroll_lines(),
            (KeyModifiers::NONE, true) => crate::platform::input::wheel_scroll_chars(),
            (KeyModifiers::ALT, _) => 1,
            _ => return false,
        };
        viewer.wheel(notches, each, horizontal);
        true
    }
}

/// FAR's viewer keys of text mode (`Viewer::ProcessKey`).
pub(super) fn text_move(key: KeyEvent) -> Option<Move> {
    let ctrl = key.modifiers == KeyModifiers::CONTROL;
    let plain = key.modifiers.is_empty();
    let ctrl_shift = key.modifiers == KeyModifiers::CONTROL | KeyModifiers::SHIFT;
    let step = match key.code {
        KeyCode::Up if plain => Move::Up,
        KeyCode::Down if plain => Move::Down,
        KeyCode::PageUp if ctrl => Move::Start,
        KeyCode::PageDown if ctrl => Move::Finish,
        KeyCode::PageUp | KeyCode::Up if plain || ctrl => Move::PageUp,
        KeyCode::PageDown | KeyCode::Down if plain || ctrl => Move::PageDown,
        KeyCode::Home if plain || ctrl => Move::Home,
        KeyCode::End if plain || ctrl => Move::End,
        KeyCode::Left if plain => Move::Left(1),
        KeyCode::Right if plain => Move::Right(1),
        KeyCode::Left if ctrl => Move::Left(COLUMNS),
        KeyCode::Right if ctrl => Move::Right(COLUMNS),
        KeyCode::Left if ctrl_shift => Move::LineStarts,
        _ => return None,
    };
    Some(step)
}

/// FAR's viewer keys of hex and dump (`Viewer::ProcessKey`): as text's up and down; Left / Right a
/// column of hex (none in dump), Ctrl+Left / Ctrl+Right the place by a character, Alt+Left /
/// Alt+Right hex's bytes per line by one, Ctrl+Alt+Left / Ctrl+Alt+Right by sixteen.
pub(super) fn bytes_move(key: KeyEvent) -> Option<Move> {
    let ctrl = key.modifiers == KeyModifiers::CONTROL;
    let alt = key.modifiers == KeyModifiers::ALT;
    let ctrl_alt = key.modifiers == KeyModifiers::CONTROL | KeyModifiers::ALT;
    let step = match key.code {
        KeyCode::Left if ctrl => Move::Roll(-1),
        KeyCode::Right if ctrl => Move::Roll(1),
        KeyCode::Left if alt => Move::Bytes(-1),
        KeyCode::Right if alt => Move::Bytes(1),
        KeyCode::Left if ctrl_alt => Move::Bytes(-16),
        KeyCode::Right if ctrl_alt => Move::Bytes(16),
        _ => return text_move(key),
    };
    Some(step)
}
