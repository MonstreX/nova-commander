//! The quick view of a file a plugin shows its own way (API 17, ADR-0038 §5; PictureView's quick view):
//! the plugins of the file's view masks asked in their order to draw it in the quick view's area, on
//! their threads, their answers looked for at the program's ticks; one not ready is asked again, one
//! passing gives way to the next, none left: the program's own quick view of the file. A plugin may put
//! a picture in real pixels over its cells (API 20, U8b) and ask to be asked again while it reads the
//! file (its "Decoding..." first). A file of a panel that is no disk's (an archive's, U13a) is copied
//! behind the screen first and its copy shown.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use super::file_copy::{Copied, FileCopy};
use crate::plugin_host::plugin_window::{Frame, Graphics, Picture};
use crate::plugin_host::{PluginHost, QuickViewed};

/// How long a file is copied without a word.
const QUIET: Duration = Duration::from_millis(300);

/// A file the plugins are asked to show.
#[derive(Debug)]
pub struct PluginShown {
    path: PathBuf,
    /// The copy of a plugin's panel's file, `path` its own once it is made; gone with the view.
    copy: Option<FileCopy>,
    /// How long the file is copied already, in seconds, once that is worth a word.
    pub copying: Option<u64>,
    /// The plugins still to ask, the one asked first.
    plugins: Vec<usize>,
    /// The area asked for, in cells.
    size: (u16, u16),
    answer: Option<Receiver<QuickViewed>>,
    /// What the plugin drew, and whose (its colour roles').
    pub frame: Option<Frame>,
    pub plugin: Option<String>,
    /// The picture it put over the frame's cells in real pixels.
    pub picture: Option<Picture>,
    /// It asked to be asked again (what it drew is not all yet).
    more: bool,
}

/// What a pump did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pumped {
    /// Nothing new.
    Same,
    /// A new frame to draw.
    Drawn,
    /// Every plugin passed: the program's quick view.
    Passed,
}

impl PluginShown {
    /// The file `path` for `plugins` (the first asked first).
    pub fn new(path: PathBuf, plugins: Vec<usize>) -> Self {
        Self {
            path,
            copy: None,
            copying: None,
            plugins,
            size: (0, 0),
            answer: None,
            frame: None,
            plugin: None,
            picture: None,
            more: false,
        }
    }

    /// The file `copy` copies, for `plugins` once it is copied.
    pub fn copied(copy: FileCopy, plugins: Vec<usize>) -> Self {
        Self {
            copy: Some(copy),
            ..Self::new(PathBuf::new(), plugins)
        }
    }

    /// The program's folder that holds its copy.
    pub fn copy_folder(&self) -> Option<PathBuf> {
        self.copy.as_ref().and_then(FileCopy::folder)
    }

    /// The copy waited for: what that changed, none once the file is there.
    fn wait_for_copy(&mut self) -> Option<Pumped> {
        let copy = self
            .copy
            .as_ref()
            .filter(|_| self.path.as_os_str().is_empty())?;
        match copy.look() {
            Copied::Here(path) => {
                self.path = path;
                self.copying = None;
                None
            }
            Copied::Failed => Some(Pumped::Passed),
            Copied::Copying(so_far) => {
                let told = (so_far >= QUIET).then_some(so_far.as_secs());
                let changed = told != self.copying;
                self.copying = told;
                Some(if changed { Pumped::Drawn } else { Pumped::Same })
            }
        }
    }

    /// The first plugin asked to draw the file in `size` cells (in real pixels by `graphics`); false
    /// when none is left to ask.
    fn ask(&mut self, host: &PluginHost, size: (u16, u16), graphics: Graphics) -> bool {
        while let Some(&plugin) = self.plugins.first() {
            if let Some(answer) = host.quick_view(plugin, &self.path, size, graphics) {
                self.answer = Some(answer);
                self.size = size;
                return true;
            }
            self.plugins.remove(0);
        }
        false
    }

    /// The plugins' answer looked for, the area now `size` cells (a new size asked again), its picture
    /// in real pixels by `graphics`.
    pub fn pump(&mut self, host: &PluginHost, size: (u16, u16), graphics: Graphics) -> Pumped {
        if let Some(waiting) = self.wait_for_copy() {
            return waiting;
        }
        // Nothing asked yet, the last answer not ready or not all, or the area's size changed: asked
        // (again).
        if self.answer.is_none() {
            if self.frame.is_some() && size == self.size && !self.more {
                return Pumped::Same;
            }
            if !self.ask(host, size, graphics) {
                return Pumped::Passed;
            }
        }
        let Some(answer) = &self.answer else {
            return Pumped::Same;
        };
        let viewed = match answer.try_recv() {
            Ok(viewed) => viewed,
            Err(TryRecvError::Empty) => return Pumped::Same,
            Err(TryRecvError::Disconnected) => QuickViewed::Pass,
        };
        self.answer = None;
        match viewed {
            QuickViewed::Drawn {
                frame,
                picture,
                more,
            } => {
                self.plugin = (self.plugins.first())
                    .and_then(|&index| host.plugins.get(index))
                    .map(|plugin| plugin.name.clone());
                self.frame = Some(frame);
                self.picture = picture;
                self.more = more;
                Pumped::Drawn
            }
            // Asked again at the next pump.
            QuickViewed::NotReady => Pumped::Same,
            QuickViewed::Pass => {
                self.plugins.remove(0);
                self.frame = None;
                self.picture = None;
                self.more = false;
                if self.ask(host, size, graphics) {
                    Pumped::Same
                } else {
                    Pumped::Passed
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "quick_view_plugin_tests.rs"]
mod tests;
