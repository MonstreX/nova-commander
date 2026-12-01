//! The plugins' settings and configurations (ADR-0016 §14), as FAR's `PluginSettings`,
//! `PluginManager::Configure` and `ConfigureCurrent` (`plugins.cpp`): a value a plugin sets is kept in
//! the program's settings as `plugins.<name>.settings.<key>` and saved with them; Options > Plugins
//! configuration lists every plugin's configurations (`plugins::hotkeys`), Enter runs one on its plugin's
//! thread and the menu comes back when it ends, closing only on Esc (FAR's loop); Shift+F9 in F11 or the
//! drive menu configures the item's plugin and that menu comes back, their Alt+Shift+F9 opens Plugins
//! configuration with that menu back after it; Alt+Shift+F9 on the panels configures a plugin's panel's
//! plugin, or opens Plugins configuration elsewhere (`FileList::ProcessKey`). A configuration that
//! changed the settings has the plugin's items read again and the plugins' panels shown read again
//! (`Update(UPDATE_KEEP_SELECTION)`).

use super::super::{App, Side};
use super::{HotkeyMenu, Pending};
use crate::plugin_host::{Event, PluginItems};

/// A menu that comes back after a configuration: which, its line, and the drive menu's side.
pub(in crate::app) type MenuPlace = (HotkeyMenu, usize, Side);

impl App {
    /// Options > Plugins configuration.
    pub(in crate::app) fn open_plugin_configs(&mut self) {
        self.plugins.commands_back = None;
        self.open_program_plugin_menu(HotkeyMenu::Config, 0);
    }

    /// Alt+Shift+F9 on the panels (FAR's `FileList::ProcessKey`): on a plugin's panel its plugin's
    /// configuration (`ConfigureCurrent`, nothing for a plugin without one), elsewhere Plugins
    /// configuration.
    pub(in crate::app) fn configure_current(&mut self) {
        let name = self.active_panel().path.provider().map(str::to_string);
        let plugin = name.and_then(|name| {
            (self.plugins.host.plugins.iter())
                .position(|loaded| loaded.name.eq_ignore_ascii_case(&name))
        });
        match plugin {
            Some(plugin) => self.configure_plugin(plugin, 0, None),
            None => self.open_plugin_configs(),
        }
    }

    /// The configuration `index` of plugin `plugin` runs on its thread; `back` (a menu and its line)
    /// comes back when it ends. A plugin without it: the menu at once (FAR's `has(iConfigure)`).
    pub(in crate::app) fn configure_plugin(
        &mut self,
        plugin: usize,
        index: usize,
        back: Option<MenuPlace>,
    ) {
        let Some(loaded) = self.plugins.host.plugins.get(plugin) else {
            return;
        };
        if index >= loaded.configs.len() {
            return back.map_or((), |place| self.menu_back_to(place));
        }
        self.plugins.configuring = Some((loaded.name.clone(), back));
        let side = self.command_side();
        self.run_plugin_item(plugin, side, |host, serial| {
            host.configure(plugin, index, side.index(), serial)
        });
    }

    /// A value plugin `plugin` set, kept to be saved with the settings.
    pub(super) fn keep_plugin_setting(&mut self, plugin: &str, key: &str, value: String) {
        let key = format!("plugins.{plugin}.settings.{key}");
        self.plugins.kept_settings.insert(key, value.into());
    }

    /// A configuration of plugin `plugin` ended. With items (the settings changed) they replace its items
    /// and every plugin's panel shown is read again (FAR's `ConfigureCurrent`: each `PLUGIN_PANEL`); the
    /// menu it was run from comes back in its turn, after the windows it showed. Its own failure is
    /// shown instead, and no menu after it.
    /// `serial`: the configuration's call; its failure ends only that call's wait.
    pub(super) fn plugin_configured(
        &mut self,
        plugin: &str,
        result: Result<Option<PluginItems>, String>,
        serial: Option<u64>,
    ) {
        // Another plugin's configuration waited for stays waited for.
        let back =
            (self.plugins.configuring).take_if(|(name, _)| name.eq_ignore_ascii_case(plugin));
        let items = match result {
            Ok(items) => items,
            Err(error) => {
                let failed = Event::Failed {
                    plugin: plugin.to_string(),
                    error,
                    serial,
                };
                self.plugins.waiting.push_back(Pending::Event(failed));
                return;
            }
        };
        if let Some(items) = items {
            if let Some(loaded) = (self.plugins.host.plugins.iter_mut())
                .find(|loaded| loaded.name.eq_ignore_ascii_case(plugin))
            {
                loaded.set_items(items);
            }
            self.reload_all_plugin_panels();
        }
        if let Some((_, Some(place))) = back {
            self.plugins.waiting.push_back(Pending::MenuBack(place));
        }
    }

    /// A configuration's menu back: over its window without buttons, never over anything else the user
    /// opened meanwhile. False when it did not come.
    pub(super) fn plugin_menu_back(&mut self, place: MenuPlace) -> bool {
        if self.overlay.is_some() && !self.plugin_busy_shown() {
            return false;
        }
        self.plugins.busy = None;
        self.menu_back_to(place);
        true
    }

    /// The menu at `place` shown again: F11's or Plugins configuration at its line, the drive menu with
    /// its drives read anew (FAR's `RetCode = SelPos`).
    pub(in crate::app) fn menu_back_to(&mut self, (menu, selected, side): MenuPlace) {
        match menu {
            HotkeyMenu::Disks => self.reopen_drive_menu(side, selected),
            HotkeyMenu::Commands | HotkeyMenu::Config => {
                self.open_program_plugin_menu(menu, selected);
            }
        }
    }

    /// Alt+Shift+F9 in F11 or the drive menu (FAR's `CommandsMenu`, `ChangeDisk`): "Plugins
    /// configuration", that menu back at its line when it closes.
    pub(in crate::app) fn open_plugin_configs_from(&mut self, back: MenuPlace) {
        self.plugins.commands_back = Some(back);
        self.open_program_plugin_menu(HotkeyMenu::Config, 0);
    }

    /// Esc in "Plugins configuration": the menu it was opened from back.
    pub(in crate::app) fn plugin_configs_closed(&mut self) {
        if let Some(place) = self.plugins.commands_back.take() {
            self.menu_back_to(place);
        }
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
