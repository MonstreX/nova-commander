//! Going through pictures in the window (PictureView's `OnNextFile`, `OnNextPage`, `OnGotoPage`): the
//! panel's next, previous, first or last picture - the zoom and the place kept as the settings say, the
//! one after it decoded ahead - a TIFF's pages and an animation's frames (stopping it), the page's
//! number typed, the picture decoded again.

use std::path::{Path, PathBuf};
use std::time::Duration;

use nc_plugin_sdk::{Host, Reply, Which};

use crate::config::{Config, Keep};
use crate::decode;
use crate::files::{Files, Go, Item};
use crate::loader::State;
use crate::view::Auto;
use crate::window::{GOTO_WAIT, PictureWindow};

/// Whether the file at `path` is one to show: not of the ignored extensions, its bytes a picture's of a
/// format not turned off, a head its decoder reads (U8g: a file named `.jpg` that is none goes on to
/// the program, as PictureView's `OpenFilePlugin` lets it go when its decoders refuse it).
pub fn is_picture(config: &Config, path: &Path) -> bool {
    !config.is_ignored(path)
        && path.is_file()
        && decode::format_of(path).is_some_and(|format| !config.is_off(&decode::name_of(format)))
        && decode::described(path).is_some()
}

/// The active panel's files with `path` the one shown; it alone when the panel is a plugin's or it is
/// not there.
pub fn panel_files(host: &Host, path: &Path) -> Files {
    let Some(panel) = host
        .panel(Which::Active)
        .filter(|panel| panel.plugin.is_none())
    else {
        return Files::single(path);
    };
    let folder = PathBuf::from(&panel.folder);
    let items = (host.panel_items(Which::Active).into_iter())
        .filter(|item| !item.folder && !item.parent)
        .map(|item| Item {
            path: (item.path.as_ref()).map_or_else(|| folder.join(&item.name), PathBuf::from),
            name: item.name,
            marked: item.selected,
        })
        .collect();
    Files::of_panel(items, path)
}

impl PictureWindow {
    /// To the picture `go` leads to, or (`pages`) the page.
    pub(crate) fn go(&mut self, go: Go, pages: bool) -> Reply {
        if pages {
            return self.page(go);
        }
        let config = &self.config;
        let found = self
            .files
            .find(go, config.loop_jump, &|path| is_picture(config, path));
        let Some(at) = found else {
            return Reply::default();
        };
        self.open(at, go);
        self.redraw()
    }

    /// The file at `at` shown: decoded ahead already or decoding, the one after it decoded ahead.
    fn open(&mut self, at: usize, go: Go) {
        let Some(path) = self.files.items.get(at).map(|item| item.path.clone()) else {
            return;
        };
        self.files.at = at;
        self.keep_view();
        self.state = match self.ahead.take() {
            Some((file, state)) if file == path => state,
            _ => State::start(path.clone(), 0),
        };
        self.head = decode::described(&path);
        self.path = path;
        self.frame = 0;
        self.playing = true;
        let onward = if matches!(go, Go::Next | Go::First) {
            Go::Next
        } else {
            Go::Previous
        };
        self.decode_ahead(onward);
    }

    /// The zoom and the place for the next picture (PictureView's "Keep zoom and pos").
    fn keep_view(&mut self) {
        self.corner = None;
        match self.config.keep {
            Keep::Nothing => {
                self.view.auto = if self.config.auto_zoom {
                    Auto::Fit
                } else {
                    Auto::Off
                };
                self.view.zoom = 1.0;
                self.view.center = (0.0, 0.0);
            }
            Keep::Center => {}
            Keep::Zoom => self.view.center = (0.0, 0.0),
            Keep::Edges => {
                self.corner = (self.picture_size()).map(|size| self.view.placed(size).0);
            }
        }
    }

    /// The picture after the one shown `onward` decoding ahead, when the settings say so.
    pub(crate) fn decode_ahead(&mut self, onward: Go) {
        if !self.config.ahead {
            self.ahead = None;
            return;
        }
        let config = &self.config;
        let found = self
            .files
            .find(onward, config.loop_jump, &|path| is_picture(config, path));
        let Some(path) = found.map(|at| self.files.items[at].path.clone()) else {
            return;
        };
        if path != self.path && self.ahead.as_ref().is_none_or(|(file, _)| *file != path) {
            self.ahead = Some((path.clone(), State::start(path, 0)));
        }
    }

    /// A TIFF's page or an animation's frame `go` leads to.
    fn page(&mut self, go: Go) -> Reply {
        let Some(picture) = self.state.picture() else {
            return Reply::default();
        };
        let (now, count) = if picture.animated() {
            (self.frame, picture.frames.len())
        } else {
            (picture.page, picture.pages)
        };
        let target = match go {
            Go::Next => now + 1,
            Go::Previous => now.wrapping_sub(1),
            Go::First => 0,
            Go::Last => count.saturating_sub(1),
        };
        self.turn_to(target)
    }

    /// The page (an animation's frame, it stopping) `target`, from 0.
    pub(crate) fn turn_to(&mut self, target: usize) -> Reply {
        let Some(picture) = self.state.picture() else {
            return Reply::default();
        };
        if picture.animated() {
            if target >= picture.frames.len() {
                return Reply::default();
            }
            self.playing = false;
            self.frame = target;
            return self.redraw();
        }
        if target >= picture.pages || target == picture.page {
            return Reply::default();
        }
        self.state = State::start(self.path.clone(), target);
        self.redraw()
    }

    /// The page's number typed gone to (Enter, or the wait over).
    pub(crate) fn go_to_typed(&mut self) -> Reply {
        let Some((number, _)) = self.goto.take() else {
            return Reply::default();
        };
        match number.checked_sub(1) {
            Some(page) => self.turn_to(page),
            None => self.redraw(),
        }
    }

    /// F5: the page shown decoded again.
    pub(crate) fn reload(&mut self) -> Reply {
        let page = self.state.picture().map_or(0, |picture| picture.page);
        self.state = State::start(self.path.clone(), page);
        self.head = decode::described(&self.path);
        self.frame = 0;
        self.playing = true;
        self.redraw()
    }

    /// The corner kept from the last picture put back on the new one.
    fn place_corner(&mut self, size: (u32, u32)) {
        let Some((left, top)) = self.corner.take() else {
            return;
        };
        let ((_, _), drawn) = self.view.placed(size);
        let area = (f64::from(self.view.area.0), f64::from(self.view.area.1));
        self.view.center = (
            left - (area.0 - drawn.0) / 2.0,
            top - (area.1 - drawn.1) / 2.0,
        );
    }

    /// A tick: the page's number typed gone to when its wait is over, the decode looked at, the
    /// animation's next frame.
    pub fn on_tick(&mut self) -> Reply {
        let waited = Duration::from_millis(u64::from(GOTO_WAIT));
        if self
            .goto
            .is_some_and(|(_, typed)| typed.elapsed() >= waited)
        {
            return self.go_to_typed();
        }
        if self.state.poll() {
            self.frame = 0;
            if let Some(size) = self.picture_size() {
                self.place_corner(size);
                self.view.clamp(size);
            }
            return self.redraw();
        }
        match &self.state {
            State::Loading(..) => self.redraw(),
            State::Ready(picture) if picture.animated() && self.playing => {
                self.frame = (self.frame + 1) % picture.frames.len();
                self.redraw()
            }
            _ => Reply {
                tick: self.next_tick(),
                ..Reply::default()
            },
        }
    }
}

#[cfg(test)]
#[path = "browse_tests.rs"]
mod tests;
