//! The console's title as FAR's windows set it (`ConsoleTitle::SetFarTitle`): the panels the active panel's
//! `{folder}` (FAR's `FileList::RefreshTitle`; a plugin's panel its own title), the tree `{folder - Tree}`,
//! the quick view `{file - Quick view}`, the info panel `{Information}`; the viewer and the editor
//! `view name` / `edit name` (FAR's `ViewerTitleFormat` / `EditorTitleFormat`, `%Lng %File`). `ui::signals`
//! adds the program's name (FAR's ` - Far`). A friend's report, 2026-12-02: the taskbar kept the folder the
//! program was started from.

use std::path::Path;

use super::{App, MainView, Overlay, Screen};
use crate::lang::msg;

impl App {
    /// The title of the window in front that is not the panels: the search's end while its dialog is up
    /// (FAR's `SetFarTitle`, until the panel's title comes back with it gone), the viewer's, the editor's.
    pub fn screen_title(&self) -> Option<String> {
        if let Some(Overlay::FindResults(results)) = &self.overlay {
            return results.done_title();
        }
        match &self.screen {
            Screen::Viewer(viewer) => Some(file_title(msg!(InViewer, "view").text(), &viewer.path)),
            Screen::Editor(editor) => Some(file_title(msg!(InEditor, "edit").text(), &editor.path)),
            Screen::Plugin(window) => Some(window.title.clone()),
            Screen::Panels => None,
        }
    }

    /// The panels' title while they are in front (FAR's `Panel::ShowConsoleTitle` of the focused one);
    /// a command's line while the program's own console is the command's (FAR's `console_session`); none
    /// while a shell fills the console.
    pub fn panels_title(&self) -> Option<String> {
        let command = (self.terminal.user_screen.as_ref()).and_then(|screen| screen.title());
        if let Some(line) = command {
            return Some(line.to_string());
        }
        if !matches!(self.screen, Screen::Panels) || self.layout.main_view != MainView::Panels {
            return None;
        }
        let side = self.active;
        let inner = if self.info_side() == Some(side) {
            msg!(InfoTitle, "Information").to_string()
        } else if self.tree_side() == Some(side) {
            let current = (self.tree_panel.as_ref()).and_then(|tree| tree.current());
            let tree = msg!(TreeTitle, "Tree").to_string();
            match current.and_then(|item| item.path.file_name().map(|name| name.to_owned())) {
                Some(name) => format!("{} - {tree}", name.to_string_lossy()),
                None => tree,
            }
        } else if self.quick_view_side() == Some(side) {
            let shown = (self.quick_view.as_ref()).and_then(|view| view.shown.as_ref());
            let title = msg!(QuickViewTitle, "Quick view").to_string();
            match shown.and_then(|shown| shown.path.file_name()) {
                Some(name) => format!("{name} - {title}"),
                None => title,
            }
        } else {
            let panel = self.active_panel();
            (panel.look.title.clone()).unwrap_or_else(|| panel.path.to_string())
        };
        Some(format!("{{{inner}}}"))
    }
}

/// FAR's `%Lng %File`: the word, then the file's name alone (`PointToName`).
fn file_title(word: &str, path: &Path) -> String {
    let name = path.file_name().map_or_else(
        || path.to_string_lossy().into_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    format!("{word} {name}")
}

#[cfg(test)]
#[path = "console_title_tests.rs"]
mod tests;
