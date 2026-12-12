//! The picture's window (PictureView's, ADR-0038): decoded on its own thread meanwhile saying so, then
//! drawn in cells, zoomed and scrolled by PictureView's keys and mouse, an animation played by ticks;
//! the panel's other pictures, a TIFF's pages and an animation's frames gone through (`browse`), the
//! files marked in the panel; full screen or under a title line; the console's title by its template.

use std::path::{Path, PathBuf};
use std::time::Instant;

use nc_plugin_sdk::{
    Color, Frame as Cells, Host, MouseAction, MouseEvent, Picture, Reply, Style, Which, Window, msg,
};

use crate::config::Config;
use crate::decode;
use crate::files::{Files, Go};
use crate::keys::{Act, act};
use crate::loader::State;
use crate::osd;
use crate::pixels::{self, Mode};
use crate::render::{self, BACKGROUND, TITLE_LINE};
use crate::setup;
use crate::template;
use crate::view::{Auto, View};

/// How often a decode in progress is looked at, in milliseconds.
pub(crate) const POLL: u32 = 50;

/// An animation frame's delay when it gives none (as the browsers', 100 ms) and the least one.
pub(crate) const DELAY: u32 = 100;
pub(crate) const LEAST_DELAY: u32 = 20;

/// How long the page's number typed waits for more digits (PictureView's `TIMER_GOTOPAGE_TIMEOUT`).
pub(crate) const GOTO_WAIT: u32 = 2000;

/// How long the picture before stays without a word while the next decodes, in milliseconds.
pub(crate) const QUIET: u128 = 1000;

/// The picture shown before, kept on the screen while the next decodes (the owner's friend, U10a: no
/// black screen between two pictures): it, its frame, its view and its file; a RAW's preview with its
/// full picture still to come (U11c).
#[derive(Debug)]
pub struct Previous {
    pub picture: crate::decode::Picture,
    pub frame: usize,
    pub view: View,
    pub path: PathBuf,
    pub finer: Option<crate::loader::Pending>,
}

impl Previous {
    /// Its file and its picture's state again: decoded, or the preview with its full picture to come.
    pub fn into_state(self) -> (PathBuf, State) {
        let state = match self.finer {
            Some(pending) => State::Rough(self.picture, pending),
            None => State::Ready(self.picture),
        };
        (self.path, state)
    }
}

/// The window.
pub struct PictureWindow {
    pub files: Files,
    pub path: PathBuf,
    pub state: State,
    /// The picture before, while `state` decodes.
    pub previous: Option<Previous>,
    /// The next picture decoded ahead, by its file.
    pub ahead: Option<(PathBuf, State)>,
    /// U11d: the pictures shown before, decoded or decoding, by their files, the latest last.
    pub kept: Vec<crate::browse::Kept>,
    /// The zoom chosen and the one a RAW's full picture was shown at instead (U11c).
    pub rescaled: Option<(f64, f64)>,
    /// The size and bits the file's head tells, while it decodes.
    pub head: Option<((u32, u32), u16)>,
    pub view: View,
    pub config: Config,
    /// The animation's frame shown, and whether it plays.
    pub frame: usize,
    pub playing: bool,
    /// The window's size in cells.
    pub size: (u16, u16),
    /// No title line.
    pub full: bool,
    /// The page's number typed and when its last digit came.
    pub goto: Option<(usize, Instant)>,
    /// The panel's marks to make: the names and on or off.
    pub marks: Vec<(String, bool)>,
    /// The picture's top left corner kept for the next one (the zoom kept from the edges).
    pub(crate) corner: Option<(f64, f64)>,
    /// The cell the left button holds the picture by.
    drag: Option<(u16, u16)>,
    /// What the picture is drawn by, and its pixels last drawn (by their key).
    pub mode: Mode,
    rendered: Option<Picture>,
    /// The title line's notice ("copied") and since when.
    pub notice: Option<(String, Instant)>,
    /// U10d: the picture over the whole monitor (the middle button), and whether the program shows one.
    pub screen: bool,
    pub screen_able: bool,
}

impl PictureWindow {
    /// The picture at `path` alone with the default settings.
    pub fn new(path: &Path) -> Self {
        Self::with(Files::single(path), Config::default())
    }

    /// The current file of `files` decoding, the settings `config`.
    pub fn with(files: Files, config: Config) -> Self {
        let path = files
            .current()
            .map(|item| item.path.clone())
            .unwrap_or_default();
        let mut view = View {
            auto: if config.auto_zoom {
                Auto::Fit
            } else {
                Auto::Off
            },
            ..View::default()
        };
        apply_config(&mut view, &config);
        let mut window = Self {
            head: decode::described(&path),
            state: State::start(path.clone(), 0),
            path,
            files,
            previous: None,
            ahead: None,
            kept: Vec::new(),
            rescaled: None,
            view,
            full: config.full_screen,
            config,
            frame: 0,
            playing: true,
            size: (80, 25),
            goto: None,
            marks: Vec::new(),
            corner: None,
            drag: None,
            mode: Mode::Cells,
            rendered: None,
            notice: None,
            screen: false,
            screen_able: false,
        };
        window.decode_ahead(Go::Next);
        window
    }

    pub(crate) fn name(&self) -> String {
        (self.path.file_name()).map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }

    /// The picture's size, decoded.
    pub(crate) fn picture_size(&self) -> Option<(u32, u32)> {
        let picture = self.state.picture()?;
        Some((picture.width(), picture.height()))
    }

    /// The picture on the screen: the one decoded, or the one before while it decodes; its frame, view
    /// and file.
    pub(crate) fn on_screen(&self) -> Option<(&crate::decode::Picture, usize, &View, &Path)> {
        match (&self.state, &self.previous) {
            (State::Ready(picture) | State::Rough(picture, _), _) => {
                Some((picture, self.frame, &self.view, &self.path))
            }
            (State::Loading(..), Some(before)) => {
                Some((&before.picture, before.frame, &before.view, &before.path))
            }
            _ => None,
        }
    }

    /// The title line: the template's, or the decode's state once the picture before has waited long.
    pub(crate) fn title_line(&self) -> String {
        if let Some(notice) = self.notice_shown() {
            return notice.to_string();
        }
        match (&self.state, &self.previous) {
            (State::Loading(_, started), Some(_)) if started.elapsed().as_millis() >= QUIET => {
                self.decoding_text(started)
            }
            _ => self.title(),
        }
    }

    fn decoding_text(&self, started: &Instant) -> String {
        let seconds = started.elapsed().as_secs();
        msg!(Decoding, "Decoding {0}... {1} s").fill(&[&self.name(), &seconds])
    }

    /// The rows above the picture: the title line's.
    fn top(&self) -> u16 {
        u16::from(!self.full && !matches!(self.mode, Mode::Screen { .. }))
    }

    /// The window's area in cells: the view's in pixels, two a cell in cells or the terminal's; over
    /// the whole monitor its pixels.
    pub(crate) fn resized(&mut self, width: u16, height: u16) {
        self.size = (width, height);
        let rows = height.saturating_sub(self.top());
        let (wide, high) = self.mode.scale();
        self.view.area = match self.mode {
            Mode::Screen { size, .. } => size,
            _ => (u32::from(width) * wide, u32::from(rows) * high),
        };
        if let Some(size) = self.picture_size() {
            self.view.clamp(size);
        }
    }

    /// The template's facts for the picture shown.
    pub fn facts(&self) -> template::Facts {
        let zoom = self
            .picture_size()
            .map_or(0, |size| self.view.percent(size));
        let mut facts = osd::facts_of(&self.path, &self.state, zoom, self.head);
        (facts.index, facts.count) = (self.files).index(&|path| !self.config.is_ignored(path));
        facts.marked = self.files.current().is_some_and(|item| item.marked);
        facts.display = self.mode.name();
        facts
    }

    /// The console's title by its template.
    pub fn title(&self) -> String {
        template::print(&self.config.title, &self.facts())
    }

    /// The next tick: a decode looked at, an animation's next frame, the page's number to go to.
    pub(crate) fn next_tick(&self) -> Option<u32> {
        let picture = match &self.state {
            State::Loading(..) | State::Rough(..) => Some(POLL),
            State::Ready(picture) if picture.animated() && self.playing => {
                let delay = picture.frames.get(self.frame).map_or(DELAY, |f| f.delay);
                Some(if delay == 0 {
                    DELAY
                } else {
                    delay.max(LEAST_DELAY)
                })
            }
            _ => None,
        };
        let goto = self.goto.map(|(_, typed)| {
            let waited = u32::try_from(typed.elapsed().as_millis()).unwrap_or(GOTO_WAIT);
            GOTO_WAIT.saturating_sub(waited).max(1)
        });
        [picture, goto, self.notice_left()]
            .into_iter()
            .flatten()
            .min()
    }

    /// Drawn again with the title and the next tick.
    pub(crate) fn redraw(&self) -> Reply {
        let mut reply = Reply::draw().title(&self.title());
        reply.tick = self.next_tick();
        reply
    }

    /// The view's acts.
    fn zoom(&mut self, act: Act, size: (u32, u32)) -> Reply {
        let view = &mut self.view;
        match act {
            Act::Scroll(dx, dy) => {
                if !view.scroll((dx, dy), size) {
                    return Reply::default();
                }
            }
            Act::Zoom(up) => view.step(up, size),
            Act::Auto => view.toggle_auto(size),
            Act::Cycle => view.cycle(size),
            Act::Hundred => {
                view.center = (0.0, 0.0);
                view.set_zoom(1.0, size);
            }
            Act::Fit | Act::Fill => {
                view.auto = if act == Act::Fit {
                    Auto::Fit
                } else {
                    Auto::Fill
                };
                view.clamp(size);
            }
            _ => return Reply::default(),
        }
        self.redraw()
    }

    /// What a key's act does (the host's parts - help, the settings, the panel's marks - aside).
    pub fn apply(&mut self, act: Act) -> Reply {
        if !matches!(act, Act::Digit(_)) {
            self.goto = None;
        }
        match act {
            // U12a (the owner's friend): Esc over the whole monitor closes the picture too, as
            // PictureView's does (`PictureView_Display.cpp:2573`); the middle button comes back.
            Act::Close => Reply::close(),
            Act::Go(go, pages) => self.go(go, pages),
            Act::Space(pages) => {
                if self.config.mark_by_space && !pages {
                    self.mark(true);
                }
                self.go(Go::Next, pages)
            }
            Act::Mark(on) => {
                self.mark(on);
                self.redraw()
            }
            Act::Digit(digit) => {
                let typed = self.goto.map_or(0, |(number, _)| number);
                self.goto = Some((
                    typed.saturating_mul(10).saturating_add(digit),
                    Instant::now(),
                ));
                self.redraw()
            }
            Act::FullScreen => {
                self.full = !self.full;
                self.resized(self.size.0, self.size.1);
                self.redraw()
            }
            Act::Reload => self.reload(),
            Act::Help | Act::Configure | Act::Copy | Act::Nothing => Reply::default(),
            _ => match self.picture_size() {
                Some(size) => self.zoom(act, size),
                None => Reply::default(),
            },
        }
    }

    /// U10d (the owner's friend): the picture over the whole monitor, or back in the window; where
    /// the program shows none, the window's own full screen (no title line) instead.
    pub fn switch_screen(&mut self) -> Reply {
        if !self.screen && !self.screen_able {
            return self.apply(Act::FullScreen);
        }
        self.screen = !self.screen;
        self.redraw()
    }

    /// The file shown marked or not, the panel's mark made after.
    pub(crate) fn mark(&mut self, on: bool) {
        let at = self.files.at;
        if let Some(item) = self.files.items.get_mut(at) {
            item.marked = on;
            self.marks.push((item.name.clone(), on));
        }
    }

    /// New settings: the view's bounds and ways taken.
    pub fn configured(&mut self, config: Config) {
        apply_config(&mut self.view, &config);
        self.config = config;
        if let Some(size) = self.picture_size() {
            self.view.clamp(size);
        }
    }

    /// A text in the middle of the window (the decode's state).
    fn centred(&self, cells: &mut Cells<'_>, text: &str) {
        osd::draw_centered(cells, text);
    }
}

/// The view's bounds and ways from the settings.
fn apply_config(view: &mut View, config: &Config) {
    view.min = config.zoom_min.map(|percent| f64::from(percent) / 100.0);
    view.max = config.zoom_max.map(|percent| f64::from(percent) / 100.0);
    view.free = config.free_position;
}

impl PictureWindow {
    /// The window's cells: the title line unless full screen, the picture or the decode's state.
    pub fn draw_cells(&self, cells: &mut Cells<'_>) {
        let back = Style::new(Color::Role(BACKGROUND), Color::Role(BACKGROUND));
        cells.fill((0, 0), (cells.width, cells.height), ' ', back);
        let top = self.top();
        if top > 0 {
            let line = Style::new(Color::Role(TITLE_LINE), Color::Role(TITLE_LINE));
            cells.fill((0, 0), (cells.width, 1), ' ', line);
            cells.text(0, 0, &self.title_line(), line);
        }
        if let Some((picture, frame, view, _)) = self.on_screen() {
            // In pixels the cells under the picture stay the background.
            if self.mode == Mode::Cells
                && let Some(frame) = picture.frames.get(frame)
            {
                let rows = cells.height.saturating_sub(top);
                render::draw(frame, view, cells, top, rows);
            }
            return;
        }
        match &self.state {
            State::Ready(_) | State::Rough(..) => {}
            State::Loading(_, started) => {
                let text = self.decoding_text(started);
                self.centred(cells, &text);
            }
            State::Failed(error) => {
                let text =
                    msg!(CannotDecode, "Cannot decode {0}: {1}").fill(&[&self.name(), error]);
                self.centred(cells, &text);
            }
        }
    }
}

impl Window for PictureWindow {
    fn init(&mut self, _host: &Host, width: u16, height: u16) -> Reply {
        self.resized(width, height);
        self.redraw()
    }

    fn draw(&mut self, _host: &Host, cells: &mut Cells<'_>) {
        self.screen_able = cells
            .graphics
            .is_some_and(|graphics| graphics.screen.is_some());
        let screen = self.screen.then_some((cells.width, cells.height));
        let mode = Mode::of(self.config.display, cells.graphics, screen);
        if mode != self.mode {
            self.mode = mode;
            self.resized(self.size.0, self.size.1);
        }
        self.draw_cells(cells);
        if let Some(picture) = self.pixel_picture(cells.width, cells.height) {
            cells.picture(picture);
        }
    }

    fn key(&mut self, host: &Host, key: &str, _ch: Option<char>) -> Reply {
        let act = act(key);
        let reply = match act {
            Act::Close if self.goto.is_some() && key.ends_with("Enter") => self.go_to_typed(),
            Act::Help => {
                host.show_help("Keys");
                Reply::default()
            }
            Act::Copy => self.copy_picture(host),
            Act::Configure => {
                if let Some(config) = setup::configure(host) {
                    self.configured(config);
                }
                self.redraw()
            }
            _ => self.apply(act),
        };
        self.send_marks(host);
        reply
    }

    fn mouse(&mut self, host: &Host, mouse: &MouseEvent) -> Reply {
        let reply = self.on_mouse(mouse);
        self.send_marks(host);
        reply
    }

    fn resize(&mut self, _host: &Host, width: u16, height: u16) -> Reply {
        self.resized(width, height);
        self.redraw()
    }

    fn tick(&mut self, _host: &Host) -> Reply {
        self.on_tick()
    }
}

impl PictureWindow {
    /// The picture in the terminal's pixels over the window of `width` x `height` cells, when it draws
    /// in them; drawn anew only when what it shows changed.
    pub(crate) fn pixel_picture(&mut self, width: u16, height: u16) -> Option<Picture> {
        let (cell, protocol) = match self.mode {
            Mode::Pixels { cell, protocol, .. } => (cell, protocol),
            Mode::Screen { size, .. } => (size, Some(nc_plugin_sdk::Protocol::Screen)),
            Mode::Cells => return None,
        };
        let (picture, at, view, path) = self.on_screen()?;
        let frame = picture.frames.get(at)?;
        let top = self.top();
        let rows = height.saturating_sub(top);
        let key = pixels::key_of(&format!(
            "{path:?}|{}|{}|{}x{}|{at}|{view:?}|{cell:?}|{width}|{rows}|{top}|{protocol:?}",
            picture.page, picture.millis, frame.width, frame.height
        ));
        if let Some(kept) = self.rendered.as_ref().filter(|kept| kept.key == key) {
            return Some(kept.clone());
        }
        let mut shown = match self.mode {
            // U10d: the monitor's every pixel, the size the key took as its cell.
            Mode::Screen { size, .. } => pixels::screen(frame, view, size, (width, height))?,
            _ => pixels::picture(frame, view, cell, (width, rows), top)?,
        };
        shown.key = key;
        shown.protocol = protocol;
        self.rendered = Some(shown.clone());
        Some(shown)
    }

    /// The marks made in the panel.
    fn send_marks(&mut self, host: &Host) {
        for (name, on) in std::mem::take(&mut self.marks) {
            host.select(Which::Active, &[name], on);
        }
    }

    /// The mouse: the right button closes, the middle one shows the whole monitor or back, the left one
    /// drags the picture, a double click switches full screen; the wheel goes to the next or the
    /// previous picture (with Ctrl page), with Alt or the left button held zooms at the cursor, with
    /// Shift about the centre.
    pub fn on_mouse(&mut self, mouse: &MouseEvent) -> Reply {
        match mouse.action {
            MouseAction::Press if mouse.right => Reply::close(),
            // U10d (the owner's friend): the middle button, the whole monitor and back; the automatic
            // zoom stays on `/`.
            MouseAction::Press if mouse.middle => self.switch_screen(),
            MouseAction::Press if mouse.left => {
                self.drag = Some((mouse.x, mouse.y));
                Reply::default()
            }
            MouseAction::Double => self.apply(Act::FullScreen),
            MouseAction::Move if mouse.left => self.dragged(mouse),
            MouseAction::Release => {
                self.drag = None;
                Reply::default()
            }
            MouseAction::Wheel(notches) if mouse.alt || mouse.left => {
                self.wheel_zoom(mouse, notches)
            }
            MouseAction::Wheel(notches) if mouse.shift => self.apply(Act::Zoom(notches > 0)),
            MouseAction::Wheel(notches) => {
                let go = if notches < 0 { Go::Next } else { Go::Previous };
                self.go(go, mouse.ctrl)
            }
            _ => Reply::default(),
        }
    }

    fn dragged(&mut self, mouse: &MouseEvent) -> Reply {
        let (Some((x, y)), Some(size)) = (self.drag, self.picture_size()) else {
            return Reply::default();
        };
        self.drag = Some((mouse.x, mouse.y));
        let (wide, high) = self.mode.scale();
        let dx = (f64::from(mouse.x) - f64::from(x)) * f64::from(wide);
        let dy = (f64::from(mouse.y) - f64::from(y)) * f64::from(high);
        if self.view.drag((dx, dy), size) {
            self.redraw()
        } else {
            Reply::default()
        }
    }

    /// The wheel zooming at the cursor as the mouse's zoom mode says.
    fn wheel_zoom(&mut self, mouse: &MouseEvent, notches: i32) -> Reply {
        let Some(size) = self.picture_size() else {
            return Reply::default();
        };
        let Some(level) = self.view.level(notches > 0, size) else {
            return Reply::default();
        };
        let row = f64::from(mouse.y.saturating_sub(self.top()));
        let (wide, high) = self.mode.scale();
        let point = (
            (f64::from(mouse.x) + 0.5) * f64::from(wide),
            (row + 0.5) * f64::from(high),
        );
        self.view
            .zoom_at(level, point, self.config.mouse_zoom, size);
        self.redraw()
    }
}

/// The picture at `path` in its window until it closes, the panel's other files gone through when it
/// is one of them; the panel's cursor on the last one shown.
pub fn show(host: &Host, path: &Path) {
    host.colors(&render::COLORS);
    let config = Config::load(&|key| host.setting(key));
    let files = crate::browse::panel_files(host, path);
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
#[path = "window_tests.rs"]
mod tests;
