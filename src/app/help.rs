//! F1: the help's window (ADR-0034, FAR's `Help`): a topic of a help file (`crate::help`) over
//! whatever was in front, which comes back when it closes. Its place in the topic, the link chosen,
//! the topics gone through (Alt+F1 / BS back), F7's search and F5's zoom; the keys are in
//! `help_keys`, the mouse in `help_mouse`, the drawing in `ui::help`.

use std::path::{Path, PathBuf};

use super::dialog::Dialog;
use super::form::Form;
use super::viewer::search::SearchParams;
use super::{App, Overlay};
use crate::help::{CONTENTS, HELP_ON_HELP, HelpFile, Link, PLUGIN_CONTENTS, Page};
use crate::lang::msg;

/// Where the help stands: a file's folder and a topic, or a search's results there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub folder: PathBuf,
    pub topic: String,
    /// F7's results for what its dialog was left with, instead of the topic.
    pub found: Option<SearchParams>,
    /// The first body line shown (FAR's `TopStr`).
    pub top: usize,
    /// The link chosen, by its place among the page's links.
    pub selected: Option<usize>,
}

/// The window's rectangle on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Frame {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

/// The help in front.
pub struct HelpWindow {
    /// What was in front: back when the help closes.
    pub under: Option<Box<Overlay>>,
    pub place: Place,
    /// The places gone through, the last on top (FAR's `Stack`).
    stack: Vec<Place>,
    file: Option<HelpFile>,
    pub page: Page,
    pub rows: Vec<crate::help::Row>,
    pub links: Vec<Link>,
    /// The whole screen (F5, FAR's `FullScreenHelp`).
    pub full_screen: bool,
    pub frame: Frame,
    /// The screen's size the window was fitted to.
    screen: (u16, u16),
    /// The title's name: the program's, or a plugin's file's `.PluginContents`.
    pub name: String,
    /// F7's dialog, over the window.
    pub search: Option<Form>,
    /// A message over the window (a topic not found); with no topic shown, the help closes with it.
    pub message: Option<Dialog>,
    /// The link a mouse button went down on (its release there follows it).
    pub pressed_link: Option<usize>,
    /// Whether a topic is shown at all (one that could not be opened leaves only the message).
    pub shown: bool,
    /// Opened by a plugin's `show_help`, whose call waits until it closes (FAR's modal `ShowHelp`).
    /// The `show_help` it answers, by its number (review R1v B3: another plugin's help over it was taken
    /// for it).
    pub for_plugin: Option<u64>,
    /// Shift+F2's plugins: the folders of those loaded as the help opened (FAR's `HIDX_PLUGINS` goes
    /// through the plugins loaded, review R1v D9).
    plugin_folders: Vec<PathBuf>,
    /// A link into another help file of the user's, followed once that file is read ahead
    /// (`help_read`).
    read_first: Option<String>,
    /// The user's help files read ahead for this window, kept for Alt+F1 and a link's contents
    /// (review R1v.7 of B2: those read them again on the screen's thread).
    read: Vec<(PathBuf, HelpFile)>,
}

/// The program's name in the help's title (FAR's `Help - Far`).
const PROGRAM: &str = "Nova Commander";

impl HelpWindow {
    /// The window's inner width (FAR's `CanvasWidth`).
    pub fn canvas_width(&self) -> usize {
        usize::from(self.frame.width.saturating_sub(2))
    }

    /// The rows the fixed lines and their separator take (FAR's `HeaderHeight`).
    pub fn header_height(&self) -> usize {
        match self.page.fixed {
            0 => 0,
            fixed => fixed + 1,
        }
    }

    /// The rows the scrolled lines take (FAR's `BodyHeight`).
    pub fn body_height(&self) -> usize {
        usize::from(self.frame.height.saturating_sub(2)).saturating_sub(self.header_height())
    }

    /// The last first line (FAR's `HelpList.size() - FixCount - BodyHeight()`).
    pub fn max_top(&self) -> usize {
        (self.page.lines.len())
            .saturating_sub(self.page.fixed)
            .saturating_sub(self.body_height())
    }

    /// Whether `link` is on a body line on the screen.
    pub fn visible(&self, link: &Link) -> bool {
        let first = self.page.fixed + self.place.top;
        link.row >= first && link.row < first + self.body_height()
    }

    /// The first link on the screen (FAR's `MoveToReference(1, 1)` from the top).
    pub fn first_visible(&mut self) {
        self.place.selected = (self.links.iter()).position(|link| self.visible(link));
    }

    /// The last link on the screen (FAR's `MoveToReference(0, 1)` from the bottom).
    pub fn last_visible(&mut self) {
        self.place.selected = (self.links.iter()).rposition(|link| self.visible(link));
    }

    /// Keeps the chosen link if it is on the screen, else the first (`last`: the last) that is.
    pub fn keep_visible(&mut self, last: bool) {
        let kept = (self.place.selected)
            .and_then(|at| self.links.get(at))
            .is_some_and(|link| self.visible(link));
        match (kept, last) {
            (true, _) => {}
            (false, false) => self.first_visible(),
            (false, true) => self.last_visible(),
        }
    }

    /// The link after the chosen one (`forward`) or before it, the text scrolled to show it; none:
    /// as it was (FAR's `MoveToReference(Forward, 0)`). With none chosen, the first after the
    /// screen's top (before it).
    pub fn step_link(&mut self, forward: bool) {
        let body = self.page.fixed..;
        let top_row = self.page.fixed + self.place.top;
        let found = match (self.place.selected, forward) {
            (Some(at), true) => (at + 1 < self.links.len()).then_some(at + 1),
            (Some(at), false) => at.checked_sub(1),
            (None, true) => (self.links.iter()).position(|link| link.row >= top_row),
            (None, false) => (self.links.iter()).rposition(|link| link.row < top_row),
        };
        let Some(at) = found.filter(|&at| body.contains(&self.links[at].row)) else {
            return;
        };
        self.place.selected = Some(at);
        let row = self.links[at].row - self.page.fixed;
        if row < self.place.top {
            self.place.top = row;
        } else if row >= self.place.top + self.body_height() {
            self.place.top = row + 1 - self.body_height();
        }
    }

    /// Scrolled to `top` (kept in range), the chosen link kept on the screen.
    pub fn scroll_to(&mut self, top: usize, last: bool) {
        self.place.top = top.min(self.max_top());
        self.keep_visible(last);
    }

    /// The page of the place laid out again at the window's width (a new topic, a zoom, a resize);
    /// false when its topic is not in its file.
    fn lay_out(&mut self) -> bool {
        let width = self.canvas_width();
        let Some(file) = &self.file else {
            return false;
        };
        let page = match &self.place.found {
            Some(params) => {
                let Some(matcher) = search::matcher(params) else {
                    return false;
                };
                file.search(&params.text, &matcher, width)
            }
            None => match file.page(&self.place.topic, width) {
                Some(page) => page,
                None => return false,
            },
        };
        self.page = page;
        self.rows = self.page.rows();
        self.links = crate::help::links(&self.rows);
        self.name = file.plugin_contents.clone().unwrap_or(PROGRAM.to_string());
        true
    }

    /// Laid out again only when the screen's size changed (the drawing asks, as FAR's
    /// `ResizeConsole`).
    pub fn keep_fitted(&mut self, size: (u16, u16)) {
        if self.screen != size {
            self.fit(size);
        }
    }

    /// The screen's size: the window placed in it (FAR's `{4, 2, ScrX - 4, ScrY - 2}`, F5 the whole
    /// screen) and the topic laid out again; the place kept.
    pub fn fit(&mut self, (width, height): (u16, u16)) {
        self.screen = (width, height);
        self.frame = if self.full_screen {
            Frame {
                x: 0,
                y: 0,
                width,
                height,
            }
        } else {
            Frame {
                x: 4.min(width),
                y: 2.min(height),
                width: width.saturating_sub(8),
                height: height.saturating_sub(4),
            }
        };
        if self.shown && self.lay_out() {
            self.place.top = self.place.top.min(self.max_top());
        }
    }

    /// Goes to `place` (a topic of another file read from its folder in the help's language): the
    /// place before it kept for Alt+F1 when `remember`; false, and the window as it was, when there
    /// is no such topic.
    fn go(&mut self, place: Place, remember: bool) -> bool {
        let plugins = place.topic == PLUGIN_CONTENTS;
        let same = place.folder == self.place.folder && !plugins && !self.showing(PLUGIN_CONTENTS);
        let language = crate::lang::chosen().help;
        let file = match (&self.file, same) {
            (Some(file), true) => Some(file.clone()),
            _ if plugins => plugins_file(&self.plugin_folders, &language),
            _ => open_place(&place.folder, &language, &mut self.read),
        };
        let before = std::mem::replace(&mut self.place, place);
        let before_file = std::mem::replace(&mut self.file, file);
        if self.lay_out() {
            if remember && self.shown {
                self.stack.push(before);
            }
            self.shown = true;
            if self.place.selected.is_none() {
                self.place.top = self.place.top.min(self.max_top());
                self.first_visible();
            }
            return true;
        }
        self.place = before;
        self.file = before_file;
        false
    }

    /// Goes to a topic as a link names it (FAR's `JumpTopic`): `<folder\>Topic` another file's,
    /// `:Topic` the program's, one with `:` a URL (opened by the system); a `<folder\>Topic` link
    /// followed from a file shown, its topic not there, shows that file's contents (FAR's
    /// `JumpTopic`; not the help opened at a topic, as a plugin's `ShowHelp` without
    /// `FHELP_USECONTENTS`). A topic not found is told.
    pub fn jump(&mut self, link: &str, program: &Path) {
        if link.find(':').is_some_and(|at| at > 0) && !link.starts_with('<') {
            // FAR's `OpenURL` with `Help.ActivateURL` 1: at once, by the system, off the UI thread
            // (the shell's handler may take its time); its failure is the system's to tell.
            let url = link.replace("~~", "~").replace("##", "#");
            let _ = std::thread::Builder::new()
                .name("help url".to_string())
                .spawn(move || crate::platform::process::open_url(&url));
            return;
        }
        let (folder, topic) = target(link, &self.place.folder, program);
        let place = |topic: &str| Place {
            folder: folder.clone(),
            topic: topic.to_string(),
            found: None,
            top: 0,
            selected: None,
        };
        let other_file =
            self.file.is_some() && link.starts_with('<') && folder != self.place.folder;
        if self.go(place(&topic), true) || (other_file && self.go(place(CONTENTS), true)) {
            return;
        }
        self.message = Some(not_found(&topic));
    }

    /// `topic` of the help file in `folder`; one not found is told.
    pub fn open_topic(&mut self, folder: PathBuf, topic: &str) {
        let place = Place {
            folder,
            topic: topic.to_string(),
            found: None,
            top: 0,
            selected: None,
        };
        if !self.go(place, true) {
            self.message = Some(not_found(topic));
        }
    }

    /// F7's results in the file shown.
    pub fn show_found(&mut self, params: &SearchParams) {
        let place = Place {
            folder: self.place.folder.clone(),
            topic: self.place.topic.clone(),
            found: Some(params.clone()),
            top: 0,
            selected: None,
        };
        self.go(place, true);
    }

    /// Alt+F1 / BS: the place before; false when there is none (the help closes).
    pub fn back(&mut self) -> bool {
        match self.stack.pop() {
            Some(place) => {
                self.go(place, false);
                true
            }
            None => false,
        }
    }

    /// The topic shown, or `Help` / `Contents` for F1 and Shift+F1's checks.
    pub fn showing(&self, topic: &str) -> bool {
        self.place.found.is_none() && self.place.topic.eq_ignore_ascii_case(topic)
    }
}

/// A link's folder and topic: `<path\>Topic` (a module's path: its folder; a `.hlf` file's: the file
/// itself, FAR's `FHELP_CUSTOMFILE`; a relative one from the current file's folder), `:Topic` the
/// program's, else the current file's.
fn target(link: &str, current: &Path, program: &Path) -> (PathBuf, String) {
    crate::help::link::parse(link, current, program)
}

/// The help file of a place: the file itself when it is one (FAR's `FHELP_CUSTOMFILE`), else the
/// folder's in `language`; the user's read ahead off the screen's thread (`help_read`) and kept in
/// `read` for the window's life.
fn open_place(
    place: &Path,
    language: &str,
    read: &mut Vec<(PathBuf, HelpFile)>,
) -> Option<HelpFile> {
    if let Some((_, file)) = read.iter().find(|(path, _)| path == place) {
        return Some(file.clone());
    }
    let file = match read::take_read(place) {
        Some(file) => file,
        None if !read::is_help_file(place) => return crate::help::open(place, language),
        None => HelpFile::read(place),
    };
    if let Some(file) = &file {
        read.push((place.to_path_buf(), file.clone()));
    }
    file
}

/// Shift+F2's topic: the help files' contents of the plugins loaded (their `folders`).
fn plugins_file(folders: &[PathBuf], language: &str) -> Option<HelpFile> {
    let title = msg!(PluginsHelpTitle, "Plugins help");
    crate::help::plugins_contents(folders, language, title.text())
}

/// FAR's "Requested help topic not found:".
fn not_found(topic: &str) -> Dialog {
    Dialog::error(
        msg!(HelpTitle, "Help").text(),
        vec![
            msg!(HelpTopicNotFound, "Requested help topic not found:").to_string(),
            topic.to_string(),
        ],
    )
}

impl App {
    /// What is in front with the help windows over it seen through: a plugin's window under the help
    /// is still up (review H1f: its plugin heard Esc on the next tick).
    pub(in crate::app) fn behind_help(&self) -> Option<&Overlay> {
        let mut front = self.overlay.as_ref();
        while let Some(Overlay::Help(window)) = front {
            front = window.under.as_deref();
        }
        front
    }

    /// What is in front under the help windows taken away, those windows kept (review R1v B5: a plugin
    /// let go took the help over its window with it); with no help in front, what is in front.
    pub(in crate::app) fn drop_behind_help(&mut self) {
        fn drop_below(window: &mut HelpWindow) {
            match window.under.as_deref_mut() {
                Some(Overlay::Help(inner)) => drop_below(inner),
                _ => window.under = None,
            }
        }
        match &mut self.overlay {
            Some(Overlay::Help(window)) => drop_below(window),
            _ => self.overlay = None,
        }
    }

    /// Whether the help a plugin's `show_help` number `asked` opened is still up, under other help
    /// windows or not.
    pub(in crate::app) fn plugin_help_up(&self, asked: u64) -> bool {
        let mut front = self.overlay.as_ref();
        while let Some(Overlay::Help(window)) = front {
            if window.for_plugin == Some(asked) {
                return true;
            }
            front = window.under.as_deref();
        }
        false
    }

    /// The program's folder, where its help files are.
    pub(super) fn program_folder(&self) -> PathBuf {
        crate::lang::program_folder()
    }

    /// F1: the help at `topic` (`:Topic`, `<folder\>Topic` as a link names it) over what is in
    /// front. A file that cannot be opened or a topic it lacks is told, and nothing else changes.
    pub(super) fn open_help(&mut self, topic: &str) {
        let program = self.program_folder();
        // A plugin's dialog in front waits aside, its session kept, and comes back after (review H1f).
        self.plugin_dialog_aside();
        let mut window = HelpWindow {
            under: self.overlay.take().map(Box::new),
            place: Place {
                folder: program.clone(),
                topic: String::new(),
                found: None,
                top: 0,
                selected: None,
            },
            stack: Vec::new(),
            file: None,
            page: Page::empty(),
            rows: Vec::new(),
            links: Vec::new(),
            full_screen: self.prefs.dialogs.help_full_screen,
            frame: Frame::default(),
            screen: (0, 0),
            name: PROGRAM.to_string(),
            search: None,
            message: None,
            pressed_link: None,
            shown: false,
            for_plugin: None,
            plugin_folders: (self.plugins.host.plugins.iter())
                .filter_map(|loaded| loaded.library.parent().map(Path::to_path_buf))
                .collect(),
            read_first: None,
            read: Vec::new(),
        };
        window.fit(self.screen_size());
        let (folder, name) = target(topic, &program, &program);
        // The file read once, its topic shown from it (it was read twice).
        match open_place(&folder, &crate::lang::chosen().help, &mut window.read) {
            None => window.message = Some(cannot_open(&folder)),
            Some(file) => {
                window.file = Some(file);
                window.place.folder = folder.clone();
                let place = Place {
                    folder,
                    topic: name.clone(),
                    found: None,
                    top: 0,
                    selected: None,
                };
                if !window.go(place, true) {
                    window.message = Some(not_found(&name));
                }
            }
        }
        self.overlay = Some(Overlay::Help(Box::new(window)));
    }

    /// Whether opening the help at `link` must read its file ahead first (`help_read`): its place.
    pub(super) fn help_to_read(&self, link: &str) -> Option<PathBuf> {
        let program = self.program_folder();
        let (place, _) = target(link, &program, &program);
        read::to_read(&place, &program).then_some(place)
    }

    /// The help closed: what was in front comes back.
    pub(super) fn close_help(&mut self, window: HelpWindow) {
        self.overlay = window.under.map(|under| *under);
    }

    /// F1 in the help: how to use it, the program's (FAR's `:Help`).
    pub(super) fn help_on_help(window: &mut HelpWindow, program: &Path) {
        if !window.showing(HELP_ON_HELP) {
            window.jump(&format!(":{HELP_ON_HELP}"), program);
        }
    }
}

/// FAR's "Cannot open the file" with the files looked for.
fn cannot_open(folder: &Path) -> Dialog {
    Dialog::error(
        msg!(HelpTitle, "Help").text(),
        vec![
            msg!(CannotOpenHelp, "Cannot open the file").to_string(),
            match read::is_help_file(folder) {
                true => folder.display().to_string(),
                false => folder.join("*.hlf").display().to_string(),
            },
        ],
    )
}

#[path = "help_keys.rs"]
mod keys;
#[path = "help_mouse.rs"]
mod mouse;
#[path = "help_read.rs"]
mod read;
#[path = "help_search.rs"]
mod search;
#[path = "help_topics.rs"]
pub(in crate::app) mod topics;

#[cfg(test)]
#[path = "help_tests.rs"]
mod tests;
