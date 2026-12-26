//! The F9 menu bar with its pull-down menus, as FAR builds it (`far/config.cpp` `ShowMainMenu`): item
//! labels with `&` hotkeys, accelerator keys, separators. Only items this program can already do are
//! listed; the rest of FAR's items come with their stages (docs/far-parity.md section 9).

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::ViewMode;
use super::command::{Command, Side};
use super::options::OptionsPage;
use crate::lang::Msg;

/// A menu line: an item or a separator (`LIF_SEPARATOR`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Item {
        /// Label with `&` before the hotkey letter, as in FAR's language file (ADR-0033).
        label: Msg,
        /// Accelerator shown on the right ("" for none).
        key: &'static str,
        command: Command,
    },
    Separator,
}

impl MenuItem {
    pub fn command(&self) -> Option<Command> {
        match self {
            Self::Item { command, .. } => Some(*command),
            Self::Separator => None,
        }
    }

    /// The hotkey letter (after `&`), lower-case.
    pub fn hotkey(&self) -> Option<char> {
        let Self::Item { label, .. } = self else {
            return None;
        };
        super::vmenu_keys::marked_hotkey(label)
    }
}

pub struct Menu {
    /// Title with `&` before the hotkey letter.
    pub title: Msg,
    pub items: &'static [MenuItem],
}

mod items;
pub use items::MENUS;
use items::{PROVIDER_MODES, item};

/// Where each title of the menu bar starts (FAR's `XPos`): two columns in, each `  Title  ` after
/// the one before.
pub fn title_positions() -> Vec<u16> {
    let mut x = 2u16;
    MENUS
        .iter()
        .map(|menu| {
            let at = x;
            let shown = menu.title.chars().filter(|&ch| ch != '&').count() + 4;
            x = x.saturating_add(u16::try_from(shown).unwrap_or(u16::MAX));
            at
        })
        .collect()
}

/// Which pull-down menu is open and which item is highlighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MenuState {
    pub menu: usize,
    pub item: usize,
    /// FAR's `TurnOffCompletely`: the tree's items are hidden (`LIF_HIDDEN`).
    pub no_tree: bool,
    /// The left and right panels' providers' own modes at Ctrl+6..9 (bit 0: Ctrl+6): listed after
    /// Detailed as FAR lists its modes 6..9 (the program has none of its own there yet).
    pub provider_modes: [u8; 2],
}

impl MenuState {
    /// Opens the menu of the active panel's side, as FAR does.
    pub fn for_side(side: Side) -> Self {
        let menu = match side {
            Side::Left => 0,
            Side::Right => MENUS.len() - 1,
        };
        Self {
            menu,
            item: 0,
            no_tree: false,
            provider_modes: [0; 2],
        }
    }

    /// The open menu's items, without those hidden; a panel's menu with its provider's modes 6..9.
    pub fn items(&self) -> Vec<MenuItem> {
        let side = match self.menu {
            0 => Some(Side::Left),
            menu if menu == MENUS.len() - 1 => Some(Side::Right),
            _ => None,
        };
        let mut items: Vec<MenuItem> = (MENUS[self.menu].items.iter())
            .filter(|item| {
                !(self.no_tree
                    && matches!(
                        item.command(),
                        Some(
                            Command::TreePanel(_)
                                | Command::Options(OptionsPage::Tree)
                                | Command::FindFolder
                        )
                    ))
            })
            .copied()
            .collect();
        if let Some(side) = side {
            let modes = self.provider_modes[side.index()];
            // After Detailed (Ctrl+5), before Alternative full (Ctrl+0), as FAR's `RealModeToDisplay`.
            let at = (items.iter())
                .position(|item| {
                    item.command() == Some(Command::SetViewMode(side, ViewMode::Detailed))
                })
                .map_or(0, |at| at + 1);
            let own = (PROVIDER_MODES.iter().enumerate().rev())
                .filter(|(bit, _)| modes & (1 << bit) != 0)
                .map(|(bit, (label, key))| {
                    item(
                        *label,
                        key,
                        Command::SetViewMode(side, ViewMode::Provider(6 + bit)),
                    )
                });
            for added in own {
                items.insert(at, added);
            }
        }
        items
    }
}

pub enum MenuOutcome {
    Stay,
    Close,
    Run(Command),
}

pub fn handle_key(state: &mut MenuState, key: KeyEvent) -> MenuOutcome {
    let items = state.items();
    let items = items.as_slice();
    match key.code {
        KeyCode::Left => switch_menu(state, MENUS.len() - 1),
        KeyCode::Right => switch_menu(state, 1),
        KeyCode::Up | KeyCode::Down | KeyCode::Home | KeyCode::End => {
            state.item = super::vmenu_keys::step(&separators(items), state.item, key.code, 1);
        }
        KeyCode::Enter => {
            if let Some(command) = items.get(state.item).and_then(MenuItem::command) {
                return MenuOutcome::Run(command);
            }
        }
        KeyCode::Esc | KeyCode::F(9) | KeyCode::F(10) => return MenuOutcome::Close,
        KeyCode::Char(ch) => {
            let hotkeys: Vec<Option<char>> = items.iter().map(MenuItem::hotkey).collect();
            if let Some((index, command)) = super::vmenu_keys::hotkey_at(&hotkeys, ch)
                .and_then(|index| Some((index, items[index].command()?)))
            {
                state.item = index;
                return MenuOutcome::Run(command);
            }
        }
        _ => {}
    }
    MenuOutcome::Stay
}

/// Left/Right: the next menu opens on its first item, as FAR's menus do (`LIF_SELECTED`).
fn switch_menu(state: &mut MenuState, offset: usize) {
    state.menu = (state.menu + offset) % MENUS.len();
    let items = state.items();
    state.item = super::vmenu_keys::first_from(&separators(&items), 0);
}

/// Which items are separators, the lines the cursor passes (`vmenu_keys::step`, review R1v E6).
fn separators(items: &[MenuItem]) -> Vec<bool> {
    (items.iter())
        .map(|item| *item == MenuItem::Separator)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyModifiers;

    fn press(state: &mut MenuState, code: KeyCode) -> MenuOutcome {
        handle_key(state, KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn navigation_wraps_around_menus_and_items() {
        let mut state = MenuState::for_side(Side::Left);
        press(&mut state, KeyCode::Left);
        assert_eq!(state.menu, MENUS.len() - 1);
        press(&mut state, KeyCode::Up);
        assert_eq!(state.item, MENUS[state.menu].items.len() - 1);
        press(&mut state, KeyCode::Down);
        assert_eq!(state.item, 0);
    }

    #[test]
    fn separators_are_skipped() {
        let mut state = MenuState {
            menu: 0,
            item: 5,
            no_tree: false,
            provider_modes: [0; 2],
        };
        press(&mut state, KeyCode::Down);
        assert_eq!(
            state.item, 7,
            "Alternative full -> Info panel, over the separator"
        );
        press(&mut state, KeyCode::Up);
        assert_eq!(state.item, 5);
    }

    #[test]
    fn switching_menus_starts_on_the_first_item() {
        let mut state = MenuState {
            menu: 0,
            item: 9,
            no_tree: false,
            provider_modes: [0; 2],
        };
        press(&mut state, KeyCode::Right);
        assert_eq!((state.menu, state.item), (1, 0));
    }

    #[test]
    fn enter_runs_the_highlighted_command() {
        let mut state = MenuState {
            menu: 1,
            item: 0,
            no_tree: false,
            provider_modes: [0; 2],
        };
        let outcome = press(&mut state, KeyCode::Enter);
        assert!(matches!(outcome, MenuOutcome::Run(Command::View)));
    }

    #[test]
    fn hotkey_letters_run_items() {
        let mut state = MenuState {
            menu: 0,
            item: 0,
            no_tree: false,
            provider_modes: [0; 2],
        };
        let outcome = press(&mut state, KeyCode::Char('L'));
        assert!(matches!(
            outcome,
            MenuOutcome::Run(Command::SetViewMode(Side::Left, ViewMode::Detailed))
        ));
    }

    /// The Commands menu's letters as FAR's, and the program's own beside them.
    #[test]
    fn the_commands_menu_has_far_s_letters() {
        assert_eq!(
            MENUS[2].items[9].hotkey(),
            Some('c'),
            "FAR's Compare folders"
        );
        assert_eq!(MENUS[2].items[9].command(), Some(Command::CompareFolders));
        assert_eq!(MENUS[2].items[13].hotkey(), Some('d'));
        assert_eq!(MENUS[2].items[14].hotkey(), Some('i'));
        assert_eq!(MENUS[2].items[0].hotkey(), Some('f'));
        assert_eq!(MENUS[2].items[1].hotkey(), Some('h'));
        assert_eq!(MENUS[2].items[2].hotkey(), Some('v'), "FAR's Video mode");
        assert_eq!(MENUS[2].items[3].hotkey(), Some('n'), "FAR's Find folder");
        assert_eq!(MenuItem::Separator.hotkey(), None);
    }

    /// The Commands menu's lower items: FAR's Plugin commands and Task list, the program's own.
    #[test]
    fn the_commands_menu_s_lower_items_have_their_letters() {
        assert_eq!(
            MENUS[2].items[16].hotkey(),
            Some('u'),
            "FAR's Plugin commands"
        );
        assert_eq!(MENUS[2].items[16].command(), Some(Command::PluginCommands));
        assert_eq!(MENUS[2].items[18].hotkey(), Some('l'), "FAR's Task list");
        assert_eq!(MENUS[2].items[18].command(), Some(Command::TaskList));
        assert_eq!(MENUS[2].items[20].hotkey(), Some('g'));
        assert_eq!(
            MENUS[2].items[21].hotkey(),
            Some('e'),
            "Choose shell: L is FAR's Task list, C its Compare folders"
        );
    }

    #[test]
    fn with_the_tree_turned_off_its_items_are_hidden() {
        let mut state = MenuState {
            menu: 3,
            item: 0,
            no_tree: true,
            provider_modes: [0; 2],
        };
        assert_eq!(state.items().len(), MENUS[3].items.len() - 1);
        press(&mut state, KeyCode::Down);
        press(&mut state, KeyCode::Down);
        assert_eq!(
            state.items()[state.item].command(),
            Some(Command::Options(OptionsPage::Interface)),
            "System, Panel, then Interface: no Tree settings"
        );
        state.menu = 0;
        assert!(
            state
                .items()
                .iter()
                .all(|item| !matches!(item.command(), Some(Command::TreePanel(_))))
        );
        state.no_tree = false;
        assert_eq!(state.items().len(), MENUS[0].items.len());
        // FAR's Commands > Find folder goes with the tree.
        state.menu = 2;
        state.no_tree = true;
        assert_eq!(state.items().len(), MENUS[2].items.len() - 1);
    }

    #[test]
    fn right_panel_opens_right_menu() {
        let state = MenuState::for_side(Side::Right);
        assert_eq!(MENUS[state.menu].title.text(), "&Right");
    }
}
