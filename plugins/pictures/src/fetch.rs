//! The pictures of a plugin's panel - an archive's, a server's (U13a; PictureView goes through them by
//! Ctrl+PgDn posted on the next item, its window closed and opened anew). The program copies the next
//! file behind the window (`Host::panel_file`, asked again at each tick), the picture shown staying
//! meanwhile; a copy that turns out to be no picture, or a file that could not be copied, is passed by.
//! The one after it is copied ahead as it is decoded ahead.

use std::path::{Path, PathBuf};
use std::time::Instant;

use nc_plugin_sdk::{Host, PanelFile, Reply, Which, msg};

use crate::browse::is_picture;
use crate::config::Config;
use crate::files::{Files, Go, Item, Place};
use crate::render;
use crate::window::{POLL, PictureWindow, QUIET};

/// The panel's file gone to, being copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted {
    /// Its place among the files.
    pub at: usize,
    /// The way that led to it.
    pub go: Go,
    pub since: Instant,
}

/// The active panel's files with `path` the one shown; it alone when it is not there. A plugin's
/// panel's file has no path of its own: `path` is the copy of the one under its cursor, of one name.
pub fn panel_files(host: &Host, path: &Path) -> Files {
    let Some(panel) = host.panel(Which::Active) else {
        return Files::single(path);
    };
    let folder = panel.plugin.is_none().then(|| PathBuf::from(&panel.folder));
    let items = host.panel_items(Which::Active);
    let current = (items.get(panel.current)).map(|item| item.name.clone());
    let mut items: Vec<Item> = (items.into_iter())
        .filter(|item| !item.folder && !item.parent)
        .map(|item| {
            let (path, place) = match (&item.path, &folder) {
                (Some(path), _) => (PathBuf::from(path), Place::Disk),
                (None, Some(folder)) => (folder.join(&item.name), Place::Disk),
                (None, None) => (PathBuf::from(&item.name), Place::Panel),
            };
            Item {
                path,
                name: item.name,
                marked: item.selected,
                place,
            }
        })
        .collect();
    put_copy(&mut items, current.as_deref(), path);
    Files::of_panel(items, path)
}

/// `copy` the file of the panel's `current` item, when that one is a plugin's of the copy's name.
fn put_copy(items: &mut [Item], current: Option<&str>, copy: &Path) {
    let same = |item: &&mut Item| {
        item.place == Place::Panel
            && Some(item.name.as_str()) == current
            && item.path.file_name() == copy.file_name()
    };
    if let Some(item) = items.iter_mut().find(same) {
        item.path = copy.to_path_buf();
        // The program's for as long as the window is up: never copied anew.
        item.place = Place::Disk;
    }
}

impl PictureWindow {
    /// The panel's file at `at` (`go` led to it) copied first, the picture shown staying.
    pub(crate) fn want(&mut self, at: usize, go: Go) -> Reply {
        self.wanted = Some(Wanted {
            at,
            go,
            since: Instant::now(),
        });
        Reply {
            tick: self.next_tick(),
            ..Reply::default()
        }
    }

    /// The tick a copy waited for needs.
    pub(crate) fn copy_tick(&self) -> Option<u32> {
        (self.wanted.is_some() || self.ahead_wanted.is_some()).then_some(POLL)
    }

    /// The title line's word on a copy that takes long.
    pub(crate) fn copying_text(&self) -> Option<String> {
        let wanted = self.wanted.as_ref()?;
        let so_far = wanted.since.elapsed();
        let name = &self.files.items.get(wanted.at)?.name;
        (so_far.as_millis() >= QUIET)
            .then(|| msg!(CopyingFile, "Copying {0}... {1} s").fill(&[name, &so_far.as_secs()]))
    }

    /// A tick: the copies waited for, then the picture's own work; the seconds of a long copy drawn.
    pub(crate) fn tick_fetching(&mut self, ask: &dyn Fn(&str) -> PanelFile) -> Reply {
        if let Some(fetched) = self.fetch(ask) {
            return fetched;
        }
        let reply = self.on_tick();
        if self.copying_text().is_some() {
            return self.redraw();
        }
        reply
    }

    /// A tick: the copies waited for asked of the program by `ask`. The reply when the one gone to came
    /// or was passed by; none: the tick's other work goes on.
    pub(crate) fn fetch(&mut self, ask: &dyn Fn(&str) -> PanelFile) -> Option<Reply> {
        let Some(wanted) = self.wanted else {
            self.fetch_ahead(ask);
            return None;
        };
        let name = self.files.items[wanted.at].name.clone();
        if !self.bring(wanted.at, ask) {
            return None;
        }
        self.wanted = None;
        if self.files.items[wanted.at].is_here() {
            self.open(wanted.at, wanted.go);
            return Some(self.redraw());
        }
        if self.files.items[wanted.at].path.as_os_str().is_empty() {
            let told = msg!(CannotCopy, "Cannot copy {0}").fill(&[&name]);
            self.notice = Some((told, Instant::now()));
        }
        // No picture after all: the next one that way.
        let _ = self.go(wanted.go, false);
        Some(self.redraw())
    }

    /// The copy of the picture after the one shown: decoding once it is there.
    fn fetch_ahead(&mut self, ask: &dyn Fn(&str) -> PanelFile) {
        if let Some((at, onward)) = self.ahead_wanted
            && self.bring(at, ask)
        {
            self.decode_ahead(onward);
        }
    }

    /// The file at `at` asked for; whether that is settled: its copy there, or the file passed by from
    /// now on (no picture; its path empty: it could not be copied).
    fn bring(&mut self, at: usize, ask: &dyn Fn(&str) -> PanelFile) -> bool {
        let config = &self.config;
        let item = &mut self.files.items[at];
        match ask(&item.name) {
            PanelFile::Copying => return false,
            PanelFile::Here(path) => {
                item.place = if is_picture(config, &path) {
                    Place::Copy
                } else {
                    Place::Never
                };
                item.path = path;
            }
            PanelFile::Lost => {
                item.place = Place::Never;
                item.path = PathBuf::new();
            }
        }
        true
    }
}

/// The picture at `path` in its window until it closes, the panel's other files gone through when it
/// is one of them; the panel's cursor on the last one shown.
pub fn show(host: &Host, path: &Path) {
    host.colors(&render::COLORS);
    let config = Config::load(&|key| host.setting(key));
    let files = panel_files(host, path);
    let from_panel = files.items.len() > 1;
    let mut window = PictureWindow::with(files, config);
    let title = window.name();
    // F1 is PictureView's "Controls": the keys.
    let _ = host.open_window(&title, Some("Keys"), &mut window);
    if from_panel && let Some(item) = window.files.current() {
        host.set_cursor_on(Which::Active, &item.name);
    }
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod tests;
