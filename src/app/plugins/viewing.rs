//! F3 on a file a plugin shows its own way (API 17, ADR-0038 §5; PictureView's F3): offered to the plugins
//! of its view masks in their order (`OPEN_VIEW`), each showing its window or passing it on; none taking
//! it, the program's viewer, while the panels are as they were. A file of a panel that is no disk's (an
//! archive's, a server's: U13a) is copied first, as for the program's viewer, and the copy offered; the
//! window's other files come copied behind the screen as it asks for them (`NcHost::panel_file`).

use std::path::{Path, PathBuf};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::keys::{KeyWait, WaitKind};
use crate::app::extracted::{Extracted, For};
use crate::app::file_copy::Copied;
use crate::app::{App, Side};
use crate::platform::files::AsText as _;
use crate::plugin_host::panel_requests::PanelFile;

impl App {
    /// F3 on the active panel's file, for the plugins of its view masks; false when none has it (the
    /// program's viewer then).
    pub(in crate::app) fn view_by_plugins(&mut self) -> bool {
        if let Some(path) = self.current_file() {
            let plugins = self.plugins_viewing(&name_of(&path));
            return self.ask_view_plugin(plugins, path, None);
        }
        let named = (self.active_panel().current()).map(|entry| entry.name.clone());
        let offered = named.is_some_and(|name| !self.plugins_viewing(&name).is_empty());
        offered && self.extract_current(For::Plugins)
    }

    /// The plugins whose view masks the file name `name` has, in their order.
    pub(in crate::app) fn plugins_viewing(&self, name: &str) -> Vec<usize> {
        (self.plugins.host.plugins.iter().enumerate())
            .filter(|(_, plugin)| {
                (plugin.view_masks.iter())
                    .filter_map(|masks| self.file_mask(masks))
                    .any(|mask| mask.matches(name))
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// The first of `plugins` asked to show `path` (a plugin's panel's file's `copy`), the others after
    /// it if it passes; false for none.
    fn ask_view_plugin(
        &mut self,
        mut plugins: Vec<usize>,
        path: PathBuf,
        copy: Option<Box<Extracted>>,
    ) -> bool {
        if plugins.is_empty() {
            return false;
        }
        let plugin = plugins.remove(0);
        let name = self.plugins.host.plugins[plugin].name.clone();
        let side = self.active;
        let folder = self.far_folder(side);
        let key = KeyEvent::new(KeyCode::F(3), KeyModifiers::NONE);
        let kind = WaitKind::View {
            path: path.clone(),
            next: plugins,
            copy,
        };
        let serial = self.wait_for_plugin(kind, &name, side, key);
        let to = (side.index(), serial);
        let how = nc_plugin_api::OPEN_VIEW;
        (self.plugins.host).open_file(plugin, (&path, how), folder.as_deref(), to);
        true
    }

    /// A plugin passed F3's file on: the next one's, then the program's viewer, while the active panel
    /// still stands on it.
    pub(super) fn view_passed(&mut self, side: Side, path: PathBuf, next: Vec<usize>) {
        if side != self.active || self.current_file().as_deref() != Some(path.as_path()) {
            return;
        }
        if !self.ask_view_plugin(next, path.clone(), None) {
            self.view_file(&path, true);
        }
    }

    /// F3's `copy` of a plugin's panel's file offered to the plugins of its view masks.
    pub(in crate::app) fn offer_copy(&mut self, copy: Extracted) {
        let plugins = self.plugins_viewing(&name_of(&copy.copy));
        self.offer_copy_to(plugins, copy);
    }

    fn offer_copy_to(&mut self, plugins: Vec<usize>, copy: Extracted) {
        if plugins.is_empty() {
            self.open_own_copy(copy);
        } else {
            let path = copy.copy.clone();
            self.ask_view_plugin(plugins, path, Some(Box::new(copy)));
        }
    }

    /// A plugin passed F3's `copy` on: the next one's, then the program's viewer, while the panels are
    /// as they were; else the copy goes.
    pub(super) fn copy_passed(&mut self, wait: &KeyWait, copy: Extracted, next: Vec<usize>) {
        if self.still_where(wait) {
            self.offer_copy_to(next, copy);
        } else {
            super::super::panel::forget_copy(copy.folder);
        }
    }

    /// The folders of the copies the plugins show by F3 now.
    pub(in crate::app) fn viewed_copies(&self) -> impl Iterator<Item = PathBuf> {
        (self.plugins.key_wait.iter())
            .chain(&self.plugins.key_late)
            .filter_map(|wait| match &wait.kind {
                WaitKind::View { copy, .. } => copy.as_ref().map(|copy| copy.folder.clone()),
                _ => None,
            })
    }

    /// `NcHost::panel_file`: the file `name` of the panel `side` for `plugin`'s window - a disk's where
    /// it is, another's copied behind the screen, the copy the window's.
    pub(super) fn window_file(&mut self, plugin: &str, side: Side, name: &str) -> PanelFile {
        let panel = &self.panels[side.index()];
        let found = (panel.entries.iter())
            .find(|entry| entry.name == name && !entry.is_dir && !entry.is_parent);
        let Some(origin) = found.map(|entry| panel.item_path(entry)) else {
            return PanelFile::Lost;
        };
        let Some(window) = self.window_of_plugin(plugin) else {
            return PanelFile::Lost;
        };
        let here = match origin.as_local() {
            Some(local) => Copied::Here(local.to_path_buf()),
            None => window.copies.ask(&origin),
        };
        match here {
            Copied::Copying(_) => PanelFile::Copying,
            Copied::Failed => PanelFile::Lost,
            // A plugin's paths are exact text: one that is none is no file it can open.
            Copied::Here(path) => {
                (path.to_str()).map_or(PanelFile::Lost, |path| PanelFile::Here(path.to_string()))
            }
        }
    }
}

fn name_of(path: &Path) -> String {
    (path.file_name()).map_or_else(String::new, |name| name.text().into_owned())
}

#[cfg(test)]
#[path = "viewing_tests.rs"]
mod tests;
