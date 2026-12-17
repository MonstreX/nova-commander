//! Going through pictures in the window (PictureView's `OnNextFile`, `OnNextPage`, `OnGotoPage`): the
//! panel's next, previous, first or last picture - the zoom and the place kept as the settings say, the
//! one after it decoded ahead - a TIFF's pages and an animation's frames (stopping it), the page's
//! number typed, the picture decoded again.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use nc_plugin_sdk::Reply;

use crate::config::{Config, Keep};
use crate::files::{Go, Item, Place};
use crate::loader::State;
use crate::view::{Auto, View};
use crate::window::{GOTO_WAIT, PictureWindow, Previous};
use crate::{config, decode, raw};

/// Whether the file at `path` is one to show: not of the ignored extensions, its bytes a picture's of a
/// format not turned off, a head its decoder reads (U8g: a file named `.jpg` that is none goes on to
/// the program, as PictureView's `OpenFilePlugin` lets it go when its decoders refuse it).
pub fn is_picture(config: &Config, path: &Path) -> bool {
    if config.is_ignored(path) || !path.is_file() {
        return false;
    }
    // U10c: a camera's RAW by its name and head; its picture is found as it decodes.
    if raw::is_raw(path) {
        return !config.is_off(raw::NAME) && raw::looks_raw(path);
    }
    decode::format_of(path).is_some_and(|format| !config.is_off(&decode::name_of(format)))
        && decode::described(path).is_some()
}

/// Whether the panel's `item` is one to go to: a file at hand by its bytes, one still in its plugin's
/// panel by its name (its bytes tell once it is copied, `fetch`).
pub fn may_show(config: &Config, item: &Item) -> bool {
    match item.place {
        Place::Never => false,
        _ if item.is_here() => is_picture(config, &item.path),
        _ => !config.is_ignored(&item.path) && config::is_named_picture(&item.path),
    }
}

/// U11d: how many pictures shown before stay decoded, and the most bytes they take together (the
/// latest one stays whatever it takes).
pub const KEPT: usize = 4;
pub const KEPT_BYTES: usize = 1 << 30;

/// U11d: a picture kept from before - its file, its state, the file's length and time when kept.
#[derive(Debug)]
pub struct Kept {
    pub path: PathBuf,
    pub state: State,
    pub stamp: Option<(u64, SystemTime)>,
}

/// The file's length and time of change, none when it cannot be told.
pub(crate) fn stamp_of(path: &Path) -> Option<(u64, SystemTime)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
}

/// `kept` (the latest last) without its oldest past `most` pictures or `bytes` of pixels.
pub(crate) fn trim(kept: &mut Vec<Kept>, most: usize, bytes: usize) {
    let size = |kept: &Kept| {
        kept.state.picture().map_or(0, |picture| {
            picture.frames.iter().map(|f| f.rgba.len()).sum()
        })
    };
    while kept.len() > most || (kept.len() > 1 && kept.iter().map(size).sum::<usize>() > bytes) {
        kept.remove(0);
    }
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
            .find(go, config.loop_jump, &|item| may_show(config, item));
        // Somewhere else now: the picture still copied is not waited for.
        let waited = self.wanted.take().is_some();
        let Some(at) = found else {
            return if waited {
                self.redraw()
            } else {
                Reply::default()
            };
        };
        if !self.files.items[at].is_here() {
            return self.want(at, go);
        }
        self.open(at, go);
        self.redraw()
    }

    /// The file at `at` shown: decoded ahead already or decoding, the one after it decoded ahead.
    pub(crate) fn open(&mut self, at: usize, go: Go) {
        let Some(path) = self.files.items.get(at).map(|item| item.path.clone()) else {
            return;
        };
        self.files.at = at;
        let view = self.view;
        self.keep_view();
        let state = self.state_for(&path);
        let gone = self.replace_state(state, view);
        self.head = decode::described(&path);
        self.path = path;
        for (file, state) in gone {
            self.keep(file, state);
        }
        self.frame = 0;
        self.playing = true;
        let onward = if matches!(go, Go::Next | Go::First) {
            Go::Next
        } else {
            Go::Previous
        };
        self.decode_ahead(onward);
    }

    /// `state` shown from now on (`view` the one the picture till now was shown with): that picture kept
    /// on the screen while `state` decodes, else nothing kept. U11d: the states let go - the picture
    /// shown before and the one till now, when not kept on the screen - by their files.
    pub(crate) fn replace_state(&mut self, state: State, view: View) -> Vec<(PathBuf, State)> {
        let old = std::mem::replace(&mut self.state, state);
        if !matches!(self.state, State::Loading(..)) {
            let before = self.previous.take().map(Previous::into_state);
            return before
                .into_iter()
                .chain([(self.path.clone(), old)])
                .collect();
        }
        let (picture, finer) = match old {
            State::Ready(picture) => (picture, None),
            State::Rough(picture, pending) => (picture, Some(pending)),
            other => return vec![(self.path.clone(), other)],
        };
        let now = Previous {
            picture,
            frame: self.frame,
            view,
            path: self.path.clone(),
            finer,
        };
        let before = self.previous.replace(now).map(Previous::into_state);
        before.into_iter().collect()
    }

    /// The picture at `path` as it stands: decoded ahead, kept from before (U11d: going back shows it
    /// at once), still on the screen, else decoding from now; the one ahead for another file kept.
    fn state_for(&mut self, path: &Path) -> State {
        if let Some((file, state)) = self.ahead.take() {
            if file == path {
                return state;
            }
            self.keep(file, state);
        }
        if let Some(at) = self.kept.iter().position(|kept| kept.path == path) {
            let kept = self.kept.remove(at);
            // A file rewritten while away is decoded anew (review of U11d, as review U8 wanted).
            if kept.stamp.is_some() && kept.stamp == stamp_of(path) {
                return kept.state;
            }
        }
        if let Some(before) = self.previous.take_if(|before| before.path == path) {
            return before.into_state().1;
        }
        State::start(path.to_path_buf(), 0)
    }

    /// U11d: the picture at `path` in `state` kept for going back to it, when the settings decode
    /// ahead; the oldest let go past [`KEPT`] pictures or [`KEPT_BYTES`]. One still decoding is let go
    /// (review of U11d: held PgDn would keep every picture passed wanted, review I7).
    pub(crate) fn keep(&mut self, path: PathBuf, state: State) {
        let decoded = matches!(state, State::Ready(_) | State::Rough(..));
        if !self.config.ahead || path == self.path || !decoded {
            return;
        }
        self.kept.retain(|kept| kept.path != path);
        let stamp = stamp_of(&path);
        self.kept.push(Kept { path, state, stamp });
        trim(&mut self.kept, KEPT, KEPT_BYTES);
    }

    /// The zoom and the place for the next picture (PictureView's "Keep zoom and pos").
    fn keep_view(&mut self) {
        self.corner = None;
        // The zoom chosen, not the one a RAW's full picture was shown at (review of U11c: it shrank
        // with every RAW).
        if let Some((chosen, set)) = self.rescaled.take()
            && self.view.zoom == set
        {
            self.view.zoom = chosen;
        }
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
        self.ahead_wanted = None;
        if !self.config.ahead {
            self.ahead = None;
            self.kept.clear();
            return;
        }
        let config = &self.config;
        let found = self
            .files
            .find(onward, config.loop_jump, &|item| may_show(config, item));
        let Some(at) = found else {
            return;
        };
        if !self.files.items[at].is_here() {
            self.ahead_wanted = Some((at, onward));
            return;
        }
        let path = self.files.items[at].path.clone();
        let kept = self.kept.iter().any(|kept| kept.path == path);
        if path != self.path && !kept && self.ahead.as_ref().is_none_or(|(file, _)| *file != path) {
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
        self.replace_state(State::start(self.path.clone(), target), self.view);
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
        self.replace_state(State::start(self.path.clone(), page), self.view);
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
        if self.notice.is_some() && self.notice_shown().is_none() {
            self.notice = None;
            return self.redraw();
        }
        let rough = matches!(self.state, State::Rough(..)).then(|| self.picture_size());
        if self.state.poll() {
            // U11c: the full picture after the preview stands as large as the preview stood.
            if let (Some(Some(old)), Some(new)) = (rough, self.picture_size())
                && old.0 != new.0
            {
                let chosen = self.view.zoom;
                self.view.zoom *= f64::from(old.0) / f64::from(new.0.max(1));
                self.rescaled = Some((chosen, self.view.zoom));
            }
            if let Some(before) = self.previous.take() {
                let (path, state) = before.into_state();
                self.keep(path, state);
            }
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
