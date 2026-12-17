//! A plugin's own window in the program (API 17, ADR-0038): a window of the Screens list showing the
//! frames its plugin draws, its keys and mouse told to the plugin, its ticks kept. The program never
//! waits for the plugin: the last frame stays until a new one comes. Also the plugins' colour roles,
//! and the program's viewer and editor a plugin opens on a file (FAR's modal `Viewer` / `Editor`), the
//! plugin told when that window closes.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant, SystemTime};

use ratatui::crossterm::event::{KeyEvent, KeyModifiers};

use super::console_input::{Mouse, MouseAction};
use super::{App, Screen};
use crate::plugin_host::plugin_window::{
    Frame, Graphics, MouseAction as WindowAction, OpenFileEnd, OpenFileRequest, Picture,
    WindowEventKind, WindowMessage, WindowMouse, WindowReply, WindowRequest,
};

/// How long an answer is awaited before Esc closes the window without its plugin (review I4: a plugin
/// stuck in its handler held the program's window for good).
const HUNG: Duration = Duration::from_secs(3);

/// An answer awaited and what it answers.
#[derive(Debug)]
struct Awaited {
    answer: Receiver<WindowReply>,
    /// The key told (the program's own when the plugin passes it).
    key: Option<KeyEvent>,
    /// A frame asked.
    draw: bool,
    since: Instant,
}

/// A plugin's window while it is up.
#[derive(Debug)]
pub struct PluginWindow {
    pub plugin: String,
    /// Its name in the Screens list; the console's title.
    pub title: String,
    /// F1's help as a link into the plugin's file; none: F1 is the plugin's.
    pub help: Option<String>,
    talk: Sender<WindowMessage>,
    /// What the plugin last drew (none yet: the window is blank).
    pub frame: Option<Frame>,
    /// The picture in real pixels over that frame's cells (API 18).
    pub picture: Option<Picture>,
    /// What its frames may show in pixels.
    pub graphics: Graphics,
    /// The cursor the plugin shows.
    pub cursor: Option<(u16, u16)>,
    /// The answers awaited, in the order the events went.
    pending: VecDeque<Awaited>,
    /// Keys the plugin passed: the program does them as its own (`ANSWER_PASS`).
    passed: Vec<KeyEvent>,
    /// A frame asked and not come yet.
    drawing: bool,
    /// The size the plugin last heard.
    size: (u16, u16),
    next_tick: Option<Instant>,
    /// The plugin closed it, or its thread is gone.
    pub closed: bool,
    /// The files of a plugin's panel it asked for, copied to the disk (API 22): gone with it.
    pub(super) copies: super::file_copy::FileCopies,
}

impl PluginWindow {
    fn new(plugin: String, request: WindowRequest, talk: Sender<WindowMessage>) -> Self {
        Self {
            plugin,
            title: request.title,
            help: request.help,
            talk,
            frame: None,
            picture: None,
            graphics: Graphics::default(),
            cursor: None,
            pending: VecDeque::new(),
            passed: Vec::new(),
            drawing: false,
            size: (0, 0),
            next_tick: None,
            closed: false,
            copies: super::file_copy::FileCopies::default(),
        }
    }

    /// A window showing `frame`, its plugin gone (the drawing's tests).
    #[cfg(test)]
    pub fn shown_for_tests(plugin: &str, frame: Frame) -> Self {
        let (talk, _) = channel();
        let request = WindowRequest {
            title: String::new(),
            help: None,
        };
        let mut window = Self::new(plugin.to_string(), request, talk);
        window.frame = Some(frame);
        window
    }

    /// `kind` told to the plugin; false when its thread no longer listens.
    fn tell(&mut self, kind: WindowEventKind) -> bool {
        self.tell_key(kind, None)
    }

    /// [`tell`](Self::tell) of the key `key` (the program's own when the plugin passes it).
    fn tell_key(&mut self, kind: WindowEventKind, key: Option<KeyEvent>) -> bool {
        if self.closed {
            return false;
        }
        let draw = matches!(kind, WindowEventKind::Draw { .. });
        let (reply, answer) = channel();
        if self
            .talk
            .send(WindowMessage::Event { kind, reply })
            .is_err()
        {
            self.closed = true;
            return false;
        }
        self.pending.push_back(Awaited {
            answer,
            key,
            draw,
            since: Instant::now(),
        });
        true
    }

    /// Whether its plugin has kept an answer past [`HUNG`]: Esc closes the window without it.
    fn hung(&self) -> bool {
        (self.pending.front()).is_some_and(|awaited| awaited.since.elapsed() >= HUNG)
    }

    /// A frame of the size it has asked for, unless one is on its way.
    fn ask_frame(&mut self) {
        if self.drawing {
            return;
        }
        let (width, height) = self.size;
        let graphics = self.graphics;
        // U10d: the monitor the program is on, asked at each draw (the window may have moved); the
        // tests' none.
        let screen = if cfg!(test) {
            None
        } else {
            crate::platform::process::screen_pixels()
        };
        self.drawing = self.tell(WindowEventKind::Draw {
            width,
            height,
            graphics,
            screen,
        });
    }

    /// The answers come so far applied; true when the screen changed. A closed window says so in
    /// [`closed`](Self::closed).
    fn take_answers(&mut self) -> bool {
        let mut changed = false;
        while let Some(awaited) = self.pending.front() {
            let reply = match awaited.answer.try_recv() {
                Ok(reply) => reply,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.closed = true;
                    return true;
                }
            };
            let Some(awaited) = self.pending.pop_front() else {
                break;
            };
            changed |= self.apply(reply, &awaited);
        }
        changed
    }

    fn apply(&mut self, reply: WindowReply, awaited: &Awaited) -> bool {
        let mut changed = false;
        // Answered with no frame (one too large: review M2) the next draw is still asked.
        if awaited.draw {
            self.drawing = false;
        }
        if let Some(frame) = reply.frame {
            // Of the size before a resize: drawn, and the new size's asked (review M1).
            let stale = (frame.width, frame.height) != self.size;
            self.frame = Some(frame);
            self.picture = reply.picture;
            changed = true;
            if stale {
                self.ask_frame();
            }
        }
        if reply.pass
            && let Some(key) = awaited.key
        {
            self.passed.push(key);
        }
        if let Some(title) = reply.title {
            self.title = title;
            changed = true;
        }
        if let Some(cursor) = reply.cursor {
            self.cursor = cursor;
            changed = true;
        }
        if let Some(tick) = reply.tick {
            self.next_tick = Some(Instant::now() + Duration::from_millis(u64::from(tick)));
        }
        if reply.close {
            self.closed = true;
            return true;
        }
        if reply.draw {
            self.ask_frame();
        }
        changed
    }

    /// The program's size now: told when it changed (a new frame asked), and the tick when it is due.
    fn keep_up(&mut self, size: (u16, u16)) {
        if size != self.size {
            self.size = size;
            let (width, height) = size;
            let _ = self.tell(WindowEventKind::Resize { width, height });
            self.ask_frame();
        }
        if self.next_tick.is_some_and(|tick| tick <= Instant::now()) {
            self.next_tick = None;
            let _ = self.tell(WindowEventKind::Tick);
        }
    }
}

impl Drop for PluginWindow {
    fn drop(&mut self) {
        // The program closes it (it ends, the window dropped another way): the plugin's call returns.
        let _ = self.talk.send(WindowMessage::Close);
    }
}

/// A file a plugin opened in the program's viewer or editor, the plugin waiting for its window's end.
#[derive(Debug)]
struct OpenedFile {
    /// None while the editor's question comes first (read-only, already open: review I3).
    window: Option<u64>,
    reply: Sender<OpenFileEnd>,
    request: OpenFileRequest,
    /// The file's time of change when opened: another one at the end means it was saved.
    changed: Option<SystemTime>,
}

/// The plugins' colour roles and the files they opened.
#[derive(Debug, Default)]
pub struct PluginWindows {
    /// Each plugin's colour roles: a name and its default (`"yellow on blue"`).
    pub colors: HashMap<String, Vec<(String, String)>>,
    opened: Vec<OpenedFile>,
    /// What the terminal draws in real pixels, as the program found it at its start and as the
    /// terminal answered (U12b).
    pub graphics: Graphics,
    /// The sixel is the terminal's answer (U12b), its cell taken as told.
    sixel_answered: bool,
}

fn changed_at(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}

impl App {
    /// U12b: the terminal told what it draws (it answers as the program starts, before any picture):
    /// the windows opened from now on draw by it; whether that changed.
    pub fn terminal_reported(&mut self, answers: crate::platform::input::TerminalAnswers) -> bool {
        let windows = &mut self.plugin_windows;
        windows
            .graphics
            .answered(&mut windows.sixel_answered, answers)
    }

    /// A plugin's window asked for: in front, its first frame asked.
    pub(super) fn open_plugin_window(
        &mut self,
        plugin: String,
        request: WindowRequest,
        talk: Sender<WindowMessage>,
    ) {
        let mut window = Box::new(PluginWindow::new(plugin, request, talk));
        window.size = (self.layout.width, self.layout.height);
        window.graphics = self.plugin_windows.graphics;
        let (width, height) = window.size;
        let _ = window.tell(WindowEventKind::Init { width, height });
        window.ask_frame();
        self.show_window(Screen::Plugin(window));
    }

    /// A plugin's window or a file it opens, in its turn.
    pub(super) fn plugin_window_event(&mut self, event: crate::plugin_host::Event) {
        use crate::plugin_host::Event;
        match event {
            Event::Window {
                plugin,
                request,
                talk,
            } => self.open_plugin_window(plugin, request, talk),
            Event::OpenFile { request, reply, .. } => self.open_plugin_file(request, reply),
            _ => {}
        }
    }

    /// A plugin's colour roles kept for its frames.
    pub(super) fn keep_plugin_colors(&mut self, plugin: String, roles: Vec<(String, String)>) {
        self.plugin_windows.colors.insert(plugin, roles);
    }

    /// The program's viewer or editor a plugin asked for, over what is in front; the plugin hears when
    /// it closes.
    pub(super) fn open_plugin_file(
        &mut self,
        request: OpenFileRequest,
        reply: Sender<OpenFileEnd>,
    ) {
        let changed = changed_at(&request.path);
        let before = self.front_window();
        if request.edit {
            self.edit_file(&request.path, false);
        } else {
            self.view_file(&request.path, false);
        }
        let front = self.front_window();
        let window =
            if front != before && matches!(self.screen, Screen::Viewer(_) | Screen::Editor(_)) {
                self.dress_plugin_file(&request);
                Some(front)
            } else if self.overlay.is_some() {
                // The editor's question first: its window, if any, found once it is answered.
                None
            } else {
                // Not opened: the plugin goes on at once.
                let _ = reply.send(OpenFileEnd::default());
                return;
            };
        self.plugin_windows.opened.push(OpenedFile {
            window,
            reply,
            request,
            changed,
        });
    }

    /// The plugin's title and code page given to the viewer or the editor in front (review I2: both
    /// were dropped).
    fn dress_plugin_file(&mut self, request: &OpenFileRequest) {
        match &mut self.screen {
            Screen::Viewer(viewer) => {
                if request.title.is_some() {
                    viewer.title.clone_from(&request.title);
                }
                if let Some(page) = request.code_page {
                    viewer.start_at(0, page);
                }
            }
            Screen::Editor(editor) => {
                if request.title.is_some() {
                    editor.plugin_bars.title.clone_from(&request.title);
                }
                if request.code_page.is_some() {
                    editor.text.kept_page = request.code_page;
                }
            }
            Screen::Panels | Screen::Plugin(_) => {}
        }
    }

    /// The plugins' windows kept up: the answers come applied, a closed one gone, the size and the
    /// ticks told; the files they opened told closed. True when the screen changed.
    pub(super) fn pump_plugin_window(&mut self) -> bool {
        let mut changed = self.end_opened_files();
        let size = (self.layout.width, self.layout.height);
        let Screen::Plugin(window) = &mut self.screen else {
            return changed;
        };
        changed |= window.take_answers();
        if window.closed {
            self.close_plugin_window();
            return true;
        }
        window.keep_up(size);
        let passed = std::mem::take(&mut window.passed);
        for key in passed {
            changed |= self.pass_window_key(key);
        }
        changed
    }

    /// The plugin's window in front closed by the program; its plugin asked for its items anew (its
    /// settings, F9 in its window, may have changed its prefixes and masks: review M9).
    fn close_plugin_window(&mut self) {
        let plugin = match &self.screen {
            Screen::Plugin(window) => Some(window.plugin.clone()),
            _ => None,
        };
        self.close_window();
        if let Some(plugin) = plugin {
            self.plugins.host.ask_items_of(&plugin);
        }
    }

    /// The files whose windows have closed: their plugins told.
    fn end_opened_files(&mut self) -> bool {
        let open: Vec<u64> = self.all_windows().map(|(id, _)| id).collect();
        let asking = self.overlay.is_some();
        let mut any = false;
        for mut file in std::mem::take(&mut self.plugin_windows.opened) {
            let path = file.request.path.clone();
            let kept = match file.window {
                Some(id) if open.contains(&id) => true,
                None if asking => true,
                // The question answered: the window it opened, if any.
                None => {
                    file.window = self.window_on_file(&path);
                    if file.window.is_some_and(|id| id == self.front_window()) {
                        self.dress_plugin_file(&file.request);
                    }
                    file.window.is_some()
                }
                // F6 between the viewer and the editor: the file still open (review M8).
                Some(_) => {
                    file.window = self.window_on_file(&path);
                    file.window.is_some()
                }
            };
            if kept {
                self.plugin_windows.opened.push(file);
                continue;
            }
            any = true;
            let saved = changed_at(&path) != file.changed;
            let _ = file.reply.send(OpenFileEnd { saved });
        }
        any
    }

    /// Whether a plugin's window is up (in front or behind): the windows cannot be switched then.
    pub(super) fn plugin_window_up(&self) -> bool {
        self.all_windows()
            .any(|(_, screen)| matches!(screen, Screen::Plugin(_)))
    }

    /// A key for the plugin's window in front (nothing over it); whether it was one.
    pub(super) fn plugin_window_key(&mut self, key: KeyEvent) -> bool {
        if self.overlay.is_some() {
            return false;
        }
        let Screen::Plugin(window) = &mut self.screen else {
            return false;
        };
        // F1 with a topic of its own: the plugin's help over it (as its dialogs').
        if key.code == ratatui::crossterm::event::KeyCode::F(1)
            && key.modifiers.is_empty()
            && let Some(link) = window.help.clone()
        {
            self.open_help(&link);
            return true;
        }
        // Its plugin stuck in its handler: Esc closes the window, the plugin told when it comes back.
        if key.code == ratatui::crossterm::event::KeyCode::Esc
            && key.modifiers.is_empty()
            && window.hung()
        {
            self.close_plugin_window();
            return true;
        }
        let ch = match key.code {
            ratatui::crossterm::event::KeyCode::Char(ch)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                Some(ch)
            }
            _ => None,
        };
        if let Some(name) = window_key_name(key) {
            let _ = window.tell_key(WindowEventKind::Key { name, ch }, Some(key));
        }
        true
    }

    /// A key its plugin passed, done as the program's own (`ANSWER_PASS`): Esc and F10 close the window
    /// (as a dialog's), the others the program's keys of any window (F12, Ctrl+Tab...).
    fn pass_window_key(&mut self, key: KeyEvent) -> bool {
        use ratatui::crossterm::event::KeyCode;
        if self.overlay.is_some() {
            return false;
        }
        if matches!(key.code, KeyCode::Esc | KeyCode::F(10)) && key.modifiers.is_empty() {
            if matches!(self.screen, Screen::Plugin(_)) {
                self.close_plugin_window();
            }
            return true;
        }
        self.switch_screen_key(key) || self.window_key(key)
    }

    /// A mouse record for the plugin's window in front; whether it was one.
    pub(super) fn plugin_window_mouse(&mut self, mouse: Mouse) -> bool {
        if self.overlay.is_some() {
            return false;
        }
        let Screen::Plugin(window) = &mut self.screen else {
            return false;
        };
        let action = match mouse.action {
            MouseAction::Moved => WindowAction::Move,
            MouseAction::DoubleClick => WindowAction::Double,
            MouseAction::Wheel(notches) => WindowAction::Wheel(notches),
            MouseAction::HorizontalWheel(notches) => WindowAction::HorizontalWheel(notches),
            MouseAction::Button if mouse.pressed.any() => WindowAction::Press,
            MouseAction::Button => WindowAction::Release,
        };
        let held = |modifier| mouse.modifiers.contains(modifier);
        let _ = window.tell(WindowEventKind::Mouse(WindowMouse {
            x: mouse.column,
            y: mouse.row,
            left: mouse.buttons.left,
            right: mouse.buttons.right,
            middle: mouse.buttons.middle,
            action,
            shift: held(KeyModifiers::SHIFT),
            ctrl: held(KeyModifiers::CONTROL),
            alt: held(KeyModifiers::ALT),
        }));
        true
    }
}

/// A key's name for a plugin's window: a dialog's, the numeric keypad's `+ - * /` as FAR names them
/// (`Add`, `Subtract`, `Multiply`, `Divide`: LookDBF's Grey keys).
pub(super) fn window_key_name(key: KeyEvent) -> Option<String> {
    use ratatui::crossterm::event::{KeyCode, KeyEventState};
    let name = super::plugins::key_name(key)?;
    let grey = match key.code {
        KeyCode::Char('+') => "Add",
        KeyCode::Char('-') => "Subtract",
        KeyCode::Char('*') => "Multiply",
        KeyCode::Char('/') => "Divide",
        _ => return Some(name),
    };
    if !key.state.contains(KeyEventState::KEYPAD) {
        return Some(name);
    }
    let prefix = &name[..name.len() - 1];
    Some(format!("{prefix}{grey}"))
}

#[cfg(test)]
#[path = "plugin_window_tests.rs"]
mod tests;
