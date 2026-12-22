//! Commands > Compare folders (FAR's `FileList::CompareDir`, far2l's on Linux): the active panel's list
//! against the other's, the files only on one side or newer there left marked (`panel::compare`).

use std::path::PathBuf;

use super::dialog::Dialog;
use super::{App, Side};
use crate::lang::msg;

impl App {
    /// FAR's command: nothing on a tree, info or quick view panel; a warning when the other panel shows
    /// no files or is hidden. Whether either disk keeps FAT's times is asked off the screen's thread.
    pub(super) fn compare_folders(&mut self) {
        let side = self.active;
        if !self.lists_files(side) {
            return;
        }
        let other = side.other();
        if !self.lists_files(other) || !self.panels[other.index()].visible {
            let lines = vec![
                msg!(
                    CompareFilePanelsRequired1,
                    "Two file panels are required to perform"
                )
                .to_string(),
                msg!(CompareFilePanelsRequired2, "the Compare folders command").to_string(),
            ];
            self.show_dialog(Dialog::error(msg!(CompareTitle, "Compare").text(), lines));
            return;
        }
        let disks: Vec<PathBuf> = (self.panels.iter())
            .filter_map(|panel| panel.path.as_local().map(std::path::Path::to_path_buf))
            .collect();
        self.wait_for(Vec::new(), move || {
            let fat_times = disks
                .iter()
                .any(|disk| crate::platform::volumes::fat_write_times(disk));
            Box::new(move |app: &mut App| app.compare_now(side, fat_times))
        });
    }

    /// The lists compared, then FAR's notice when nothing is left marked on either side.
    fn compare_now(&mut self, side: Side, fat_times: bool) {
        let [left, right] = &mut self.panels;
        let (this, that) = match side {
            Side::Left => (left, right),
            Side::Right => (right, left),
        };
        this.compare_with(that, fat_times);
        if this.selected.is_empty() && that.selected.is_empty() {
            let lines = vec![
                msg!(CompareSameFolders1, "The folders contents seems").to_string(),
                msg!(CompareSameFolders2, "to be identical").to_string(),
            ];
            self.show_dialog(Dialog::message(msg!(CompareTitle, "Compare").text(), lines));
        }
    }

    /// Whether the panel on `side` is a list of files (its own or a plugin's), not a tree, an info
    /// panel or a quick view.
    fn lists_files(&self, side: Side) -> bool {
        ![self.info_side(), self.tree_side(), self.quick_view_side()].contains(&Some(side))
    }
}

#[cfg(test)]
#[path = "compare_folders_tests.rs"]
mod tests;
