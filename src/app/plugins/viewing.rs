//! F3 on a file a plugin shows its own way (API 17, ADR-0038 §5; PictureView's F3): offered to the plugins
//! of its view masks in their order (`OPEN_VIEW`), each showing its window or passing it on; none taking
//! it, the program's viewer, while the panels are as they were.

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::keys::WaitKind;
use crate::app::{App, Side};
use crate::platform::files::AsText as _;

impl App {
    /// F3 on the active panel's file on a disk, for the plugins of its view masks; false when none has
    /// it (the program's viewer then).
    pub(in crate::app) fn view_by_plugins(&mut self) -> bool {
        let Some(path) = self.current_file() else {
            return false;
        };
        let name = (path.file_name()).map_or_else(String::new, |name| name.text().into_owned());
        let plugins = self.plugins_viewing(&name);
        self.ask_view_plugin(plugins, path)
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

    /// The first of `plugins` asked to show `path`, the others after it if it passes; false for none.
    fn ask_view_plugin(&mut self, mut plugins: Vec<usize>, path: PathBuf) -> bool {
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
        if !self.ask_view_plugin(next, path.clone()) {
            self.view_file(&path, true);
        }
    }
}
