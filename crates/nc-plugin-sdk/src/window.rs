//! A plugin's own window, its view of a file and the program's viewer and editor on a file (API 17,
//! ADR-0038): implement [`Window`] and show it with [`Host::open_window`]; the program draws the
//! [`Frame`]s it fills. Its calls come on the plugin's thread while `open_window` waits, one at a time; a
//! panic in one closes the window, reported in the plugin's log.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use crate::api::{self, NcCell, NcColorRole, NcStr, NcWindow, NcWindowAnswer, NcWindowEvent};
pub use crate::picture::{Graphics, Picture, Protocol};
use crate::{Error, ErrorKind, Host, panic_text};

/// A colour of a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Rgb(u8, u8, u8),
    /// One of the console's 16 (0 black ... 15 white, FAR's order).
    Index(u8),
    /// Colour role `n` of the last [`Host::colors`]: its foreground for a cell's `fg`, its background
    /// for its `bg`, as the theme gives it.
    Role(usize),
}

impl Color {
    fn code(self) -> u32 {
        match self {
            Self::Rgb(red, green, blue) => {
                api::COLOR_RGB | u32::from_be_bytes([0, red, green, blue])
            }
            Self::Index(index) => api::COLOR_INDEX | u32::from(index & 15),
            Self::Role(index) => api::COLOR_ROLE | u32::try_from(index).unwrap_or(0) & 0x00ff_ffff,
        }
    }
}

/// How a cell looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub underline: bool,
    pub reverse: bool,
}

impl Style {
    /// `fg` on `bg`.
    pub const fn new(fg: Color, bg: Color) -> Self {
        Self {
            fg,
            bg,
            bold: false,
            underline: false,
            reverse: false,
        }
    }

    /// Colour role `n` for both.
    pub const fn role(n: usize) -> Self {
        Self::new(Color::Role(n), Color::Role(n))
    }

    fn attrs(self) -> u32 {
        (if self.bold { api::CELL_BOLD } else { 0 })
            | (if self.underline {
                api::CELL_UNDERLINE
            } else {
                0
            })
            | (if self.reverse { api::CELL_REVERSE } else { 0 })
    }
}

impl Default for Style {
    fn default() -> Self {
        Self::new(Color::Index(7), Color::Index(0))
    }
}

/// The cells a window or a view fills, row by row.
pub struct Frame<'a> {
    pub width: u16,
    pub height: u16,
    cells: &'a mut [NcCell],
    /// What the frame may show in pixels (a window's, from API 18).
    pub graphics: Option<Graphics>,
    /// The picture put over the cells.
    pub picture: Option<Picture>,
}

impl<'a> Frame<'a> {
    /// A frame over `cells` (`width` * `height` of them; fewer: the rows past them are not there).
    pub fn new(width: u16, height: u16, cells: &'a mut [NcCell]) -> Self {
        Self {
            width,
            height,
            cells,
            graphics: None,
            picture: None,
        }
    }

    /// A picture in real pixels over the cells (when [`Frame::graphics`] is there); the last one put
    /// stays. Its pixels must be `size`'s RGBA.
    pub fn picture(&mut self, picture: Picture) {
        let (width, height) = picture.size;
        let wanted = usize::try_from(u64::from(width) * u64::from(height) * 4).ok();
        if self.graphics.is_some() && wanted == Some(picture.pixels.len()) {
            self.picture = Some(picture);
        }
    }

    /// The cell at `x`, `y` set; nothing outside.
    pub fn put(&mut self, x: u16, y: u16, ch: char, style: Style) {
        if x >= self.width || y >= self.height {
            return;
        }
        let at = usize::from(y) * usize::from(self.width) + usize::from(x);
        if let Some(cell) = self.cells.get_mut(at) {
            *cell = NcCell {
                ch: u32::from(ch),
                fg: style.fg.code(),
                bg: style.bg.code(),
                attrs: style.attrs(),
            };
        }
    }

    /// `text` from `x`, `y` to the frame's edge, a wide character taking two cells; the column after
    /// it.
    pub fn text(&mut self, x: u16, y: u16, text: &str, style: Style) -> u16 {
        let mut at = x;
        for ch in text.chars() {
            let width =
                u16::try_from(unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0)).unwrap_or(1);
            if width == 0 {
                continue;
            }
            if at.saturating_add(width) > self.width {
                break;
            }
            self.put(at, y, ch, style);
            if width > 1 {
                self.put(at + 1, y, ' ', style);
            }
            at += width;
        }
        at
    }

    /// The cells of `width` x `height` from `x`, `y` set to `ch`.
    pub fn fill(
        &mut self,
        (x, y): (u16, u16),
        (width, height): (u16, u16),
        ch: char,
        style: Style,
    ) {
        for row in y..y.saturating_add(height) {
            for column in x..x.saturating_add(width) {
                self.put(column, row, ch, style);
            }
        }
    }
}

/// What happened with the mouse in a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Double,
    Move,
    /// The wheel's notches, up positive.
    Wheel(i32),
    /// The horizontal wheel's, right positive.
    HorizontalWheel(i32),
}

/// A mouse event at a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseEvent {
    pub x: u16,
    pub y: u16,
    pub left: bool,
    pub right: bool,
    pub middle: bool,
    pub action: MouseAction,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// A window's answer to what happened.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reply {
    /// Drawn again ([`Window::draw`] called).
    pub draw: bool,
    /// Closed: [`Host::open_window`] returns.
    pub close: bool,
    /// The key or click left to the program.
    pub pass: bool,
    /// The next [`Window::tick`] in milliseconds.
    pub tick: Option<u32>,
    /// The console's title from now on.
    pub title: Option<String>,
    /// The cursor at a cell, or hidden (`Some(None)`); none: as it was.
    pub cursor: Option<Option<(u16, u16)>>,
}

impl Reply {
    /// Drawn again.
    pub fn draw() -> Self {
        Self {
            draw: true,
            ..Self::default()
        }
    }

    /// Closed.
    pub fn close() -> Self {
        Self {
            close: true,
            ..Self::default()
        }
    }

    /// Left to the program.
    pub fn pass() -> Self {
        Self {
            pass: true,
            ..Self::default()
        }
    }

    /// With the next tick in `milliseconds`.
    pub fn tick(mut self, milliseconds: u32) -> Self {
        self.tick = Some(milliseconds.max(1));
        self
    }

    /// With the console's title.
    pub fn title(mut self, title: &str) -> Self {
        self.title = Some(title.to_string());
        self
    }
}

/// A plugin's own full-screen window.
pub trait Window {
    /// Opened, `width` x `height` (a draw comes next).
    fn init(&mut self, _host: &Host, _width: u16, _height: u16) -> Reply {
        Reply::default()
    }

    /// Its cells: all blank before.
    fn draw(&mut self, host: &Host, frame: &mut Frame<'_>);

    /// A key by its name as a dialog's ("Ctrl+F7", "Shift+Tab", "a"), and the character it types.
    fn key(&mut self, host: &Host, key: &str, ch: Option<char>) -> Reply;

    /// The mouse.
    fn mouse(&mut self, _host: &Host, _mouse: &MouseEvent) -> Reply {
        Reply::default()
    }

    /// The console's size changed (a draw comes next).
    fn resize(&mut self, _host: &Host, _width: u16, _height: u16) -> Reply {
        Reply::default()
    }

    /// The tick it asked for.
    fn tick(&mut self, _host: &Host) -> Reply {
        Reply::default()
    }

    /// The program closes it (it ends, the plugin is unloaded).
    fn closed(&mut self, _host: &Host) {}
}

/// What [`Plugin::quick_view`](crate::Plugin::quick_view) did with the quick view's area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewed {
    Drawn,
    /// Drawn, and asked again at the program's next tick (API 20: what it shows while it reads the
    /// file elsewhere, then the file).
    DrawnMore,
    /// Not ready: asked again at the program's next tick.
    NotReady,
    /// Not its file: the program's quick view.
    Pass,
}

/// A window's state behind the handler: the window, the host, the title and the picture's pixels
/// handed back (alive until the next call, the host reading them after the handler returns).
struct Shown<'a> {
    window: &'a mut dyn Window,
    host: Host,
    title: String,
    pixels: Vec<u8>,
}

/// A draw: the frame's cells filled, its picture handed to the host through `event.picture`.
fn draw_event(window: &mut dyn Window, host: &Host, event: &NcWindowEvent, pixels: &mut Vec<u8>) {
    let count =
        usize::try_from(event.width).unwrap_or(0) * usize::try_from(event.height).unwrap_or(0);
    if event.cells.is_null() || count == 0 {
        return;
    }
    // SAFETY: the host hands `width * height` cells at `cells`, its own, through the call.
    let cells = unsafe { std::slice::from_raw_parts_mut(event.cells, count) };
    let mut frame = Frame::new(size(event.width), size(event.height), cells);
    frame.graphics = graphics_of(
        (event.cell_width, event.cell_height),
        event.graphics,
        event.picture,
    );
    window.draw(host, &mut frame);
    // SAFETY: the host's picture, valid through the call when not null.
    unsafe { hand_picture(&mut frame, event.picture, pixels) };
}

/// The real pixels a frame may take: a cell of `cell` pixels by the protocol `found`; none without a
/// picture to put them in or a cell.
fn graphics_of(cell: (u32, u32), found: u32, out: *mut api::NcPicture) -> Option<Graphics> {
    (!out.is_null() && cell.0 > 0 && cell.1 > 0).then(|| Graphics {
        cell,
        found: Protocol::of(found),
    })
}

/// The frame's picture, if it put one, handed to the host at `out`, its pixels kept in `pixels`.
///
/// # Safety
/// `out` is null or the host's picture, valid through the call.
unsafe fn hand_picture(frame: &mut Frame<'_>, out: *mut api::NcPicture, pixels: &mut Vec<u8>) {
    let Some(picture) = frame.picture.take().filter(|_| !out.is_null()) else {
        return;
    };
    *pixels = picture.pixels;
    // SAFETY: the caller's promise; not null.
    let out = unsafe { &mut *out };
    *out = api::NcPicture {
        x: u32::from(picture.at.0),
        y: u32::from(picture.at.1),
        cols: u32::from(picture.cells.0),
        rows: u32::from(picture.cells.1),
        width: picture.size.0,
        height: picture.size.1,
        pixels: pixels.as_ptr(),
        len: pixels.len(),
        key: picture.key,
        protocol: Protocol::code(picture.protocol),
    };
}

unsafe extern "C" fn handler(
    state: *mut c_void,
    event: *const NcWindowEvent,
    answer: *mut NcWindowAnswer,
) -> i32 {
    // SAFETY: the state `open_window` handed the host, alive while it waits; one call at a time.
    let shown = unsafe { &mut *state.cast::<Shown<'_>>() };
    // SAFETY: the host's event and answer, valid through the call.
    let (event, answer) = unsafe { (&*event, &mut *answer) };
    let host = shown.host;
    let window = &mut *shown.window;
    let pixels = &mut shown.pixels;
    let done = catch_unwind(AssertUnwindSafe(|| match event.kind {
        api::WINDOW_INIT => window.init(&host, size(event.width), size(event.height)),
        api::WINDOW_DRAW => {
            draw_event(window, &host, event, pixels);
            Reply::default()
        }
        api::WINDOW_KEY => {
            // SAFETY: the host's key name, valid through the call.
            let key = unsafe { event.key.as_str() };
            window.key(
                &host,
                key,
                char::from_u32(event.ch).filter(|&ch| ch != '\0'),
            )
        }
        api::WINDOW_MOUSE => window.mouse(&host, &mouse_of(event)),
        api::WINDOW_RESIZE => window.resize(&host, size(event.width), size(event.height)),
        api::WINDOW_TICK => window.tick(&host),
        api::WINDOW_CLOSE => {
            window.closed(&host);
            Reply::default()
        }
        _ => Reply::default(),
    }));
    match done {
        Ok(reply) => {
            write_answer(answer, &reply, &mut shown.title);
            0
        }
        Err(_) => {
            host.log(&panic_text());
            1
        }
    }
}

fn size(value: u32) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

fn write_answer(answer: &mut NcWindowAnswer, reply: &Reply, title: &mut String) {
    let mut flags = 0;
    if reply.draw {
        flags |= api::ANSWER_DRAW;
    }
    if reply.close {
        flags |= api::ANSWER_CLOSE;
    }
    if reply.pass {
        flags |= api::ANSWER_PASS;
    }
    if let Some(text) = &reply.title {
        flags |= api::ANSWER_TITLE;
        title.clone_from(text);
        answer.title = NcStr::new(title);
    }
    if let Some(cursor) = reply.cursor {
        flags |= api::ANSWER_CURSOR;
        let (x, y) = cursor.map_or((u32::MAX, u32::MAX), |(x, y)| (u32::from(x), u32::from(y)));
        answer.cursor_x = x;
        answer.cursor_y = y;
    }
    answer.flags = flags;
    answer.tick = reply.tick.unwrap_or(0);
}

fn mouse_of(event: &NcWindowEvent) -> MouseEvent {
    let action = match event.mouse {
        api::WINDOW_MOUSE_RELEASE => MouseAction::Release,
        api::WINDOW_MOUSE_DOUBLE => MouseAction::Double,
        api::WINDOW_MOUSE_MOVE => MouseAction::Move,
        api::WINDOW_MOUSE_WHEEL => MouseAction::Wheel(event.wheel),
        api::WINDOW_MOUSE_HWHEEL => MouseAction::HorizontalWheel(event.wheel),
        _ => MouseAction::Press,
    };
    MouseEvent {
        x: u16::try_from(event.x).unwrap_or(0),
        y: u16::try_from(event.y).unwrap_or(0),
        left: event.buttons & api::MOUSE_LEFT != 0,
        right: event.buttons & api::MOUSE_RIGHT != 0,
        middle: event.buttons & api::MOUSE_MIDDLE != 0,
        action,
        shift: event.modifiers & api::MOD_SHIFT != 0,
        ctrl: event.modifiers & api::MOD_CTRL != 0,
        alt: event.modifiers & api::MOD_ALT != 0,
    }
}

impl Host {
    /// `window` shown full screen (its name `title` in the Screens list, F1 its `help` topic, none: its
    /// own key) until it closes or the program closes it. Fails when it could not be shown (while the
    /// plugin starts, in a panel's quiet call).
    pub fn open_window(
        &self,
        title: &str,
        help: Option<&str>,
        window: &mut dyn Window,
    ) -> Result<(), Error> {
        let mut shown = Shown {
            window,
            host: *self,
            title: String::new(),
            pixels: Vec::new(),
        };
        let raw = NcWindow {
            size: size_of::<NcWindow>(),
            flags: 0,
            title: NcStr::new(title),
            handler,
            handler_state: (&raw mut shown).cast(),
            help: NcStr::new(help.unwrap_or("")),
        };
        let table = self.table();
        // SAFETY: the host's own function with its own context, on the plugin's thread; the window and
        // its state live through the call, which calls the handler on this thread only.
        let done = unsafe { (table.window)(table.context, &raw const raw) };
        if done == 0 {
            Ok(())
        } else {
            Err(Error::new(
                ErrorKind::Other,
                "The window could not be shown".to_string(),
            ))
        }
    }

    /// The plugin's colour roles: each its name in a theme (`plugins.<plugin>.<name>`) and its default
    /// (`"yellow on blue"`); [`Color::Role`]`(n)` is the `n`th of them.
    pub fn colors(&self, roles: &[(&str, &str)]) {
        let raw: Vec<NcColorRole> = roles
            .iter()
            .map(|(name, default)| NcColorRole {
                name: NcStr::new(name),
                default: NcStr::new(default),
            })
            .collect();
        let table = self.table();
        // SAFETY: the host's own function with its own context, on the plugin's thread; the roles and
        // their texts live through the call.
        let _ = unsafe { (table.colors)(table.context, raw.as_ptr(), raw.len()) };
    }

    /// The program's viewer on the disk's file `path` (`title` its name; `code_page` the file's), until
    /// it closes.
    pub fn view_file(&self, path: &Path, title: Option<&str>, code_page: Option<u32>) -> bool {
        self.open_file(path, title, api::OPEN_FILE_VIEW, code_page)
            .is_some()
    }

    /// The program's editor on the disk's file `path`, until it closes: whether it saved the file; none
    /// when it did not open.
    pub fn edit_file(
        &self,
        path: &Path,
        title: Option<&str>,
        code_page: Option<u32>,
    ) -> Option<bool> {
        self.open_file(path, title, api::OPEN_FILE_EDIT, code_page)
            .map(|answer| answer & api::OPEN_FILE_SAVED != 0)
    }

    fn open_file(
        &self,
        path: &Path,
        title: Option<&str>,
        how: u32,
        code_page: Option<u32>,
    ) -> Option<u32> {
        let path = path.to_string_lossy();
        let how = how | code_page.map_or(0, |_| api::OPEN_FILE_CODE_PAGE);
        let mut answer = 0u32;
        let table = self.table();
        // SAFETY: the host's own function with its own context, on the plugin's thread; the texts and the
        // answer live through the call.
        let done = unsafe {
            (table.open_file)(
                table.context,
                NcStr::new(&path),
                NcStr::new(title.unwrap_or("")),
                how,
                code_page.unwrap_or(0),
                &raw mut answer,
            )
        };
        (done == 0).then_some(answer)
    }
}

pub(crate) unsafe extern "C" fn view<P: crate::Plugin>(
    raw: *mut c_void,
    path: NcStr,
    width: u32,
    height: u32,
    cells: *mut NcCell,
    pixels: *mut api::NcViewPixels,
) -> i32 {
    // SAFETY: the host passes back the state of this table.
    let state = unsafe { crate::state::<P>(raw) };
    // SAFETY: the host's text lives through the call.
    let path = std::path::PathBuf::from(unsafe { path.as_str() });
    let count = usize::try_from(width).unwrap_or(0) * usize::try_from(height).unwrap_or(0);
    if cells.is_null() || count == 0 {
        return api::VIEW_PASS;
    }
    // SAFETY: the host hands `width * height` cells at `cells`, its own, through the call.
    let cells = unsafe { std::slice::from_raw_parts_mut(cells, count) };
    let mut frame = Frame::new(size(width), size(height), cells);
    // SAFETY: the host's, valid through the call when not null.
    let out = match unsafe { pixels.as_ref() } {
        Some(given) => {
            let cell = (given.cell_width, given.cell_height);
            frame.graphics = graphics_of(cell, given.graphics, given.picture);
            given.picture
        }
        None => std::ptr::null_mut(),
    };
    let plugin = &mut state.plugin;
    let viewed = catch_unwind(AssertUnwindSafe(|| plugin.quick_view(&path, &mut frame)));
    if matches!(viewed, Ok(Viewed::Drawn | Viewed::DrawnMore)) {
        // SAFETY: the host's picture, valid through the call when not null.
        unsafe { hand_picture(&mut frame, out, &mut state.view_pixels) };
    }
    match viewed {
        Ok(Viewed::Drawn) => api::VIEW_DRAWN,
        Ok(Viewed::DrawnMore) => api::VIEW_DRAWN_MORE,
        Ok(Viewed::NotReady) => api::VIEW_NOT_READY,
        Ok(Viewed::Pass) => api::VIEW_PASS,
        Err(_) => {
            state.error = panic_text();
            -1
        }
    }
}

#[cfg(test)]
#[path = "window_tests.rs"]
pub(crate) mod tests;
