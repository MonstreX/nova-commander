//! A picture over the whole monitor on Linux (U10d2, ADR-0039): the pictures plugin's real full
//! screen where there is a display (X11 or Wayland). A window of the program's own without frames,
//! full screen, made by winit on a thread of its own and painted by softbuffer; made when a picture
//! is shown and destroyed when it is taken away. The window has the focus while it stands, so its
//! keys and clicks are written as the bytes xterm sends for them into the terminal's input
//! ([`inject_terminal_bytes`]): the plugin hears them as it hears the terminal's (the middle button
//! or Esc back). With no display there is no window: the plugin's own full screen.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey, PhysicalKey};
use winit::monitor::MonitorHandle;
use winit::platform::x11::EventLoopBuilderExtX11;
use winit::window::{Fullscreen, Window, WindowId};

use super::input::inject_terminal_bytes;
use crate::platform::tty::encode::{
    Held, WindowButton, WindowKey, WindowMouse, key_bytes, mouse_bytes,
};

/// The wheel's pixels (a touchpad's) that make one notch.
const PIXELS_A_NOTCH: f64 = 40.0;

/// What the window's thread is told.
enum Command {
    /// The picture's pixels' size and its pixels (blue, green, red and a byte left).
    Show((u32, u32), Vec<u8>),
    Hide,
}

/// The window's thread, once it runs: how to tell it, the monitor's pixels it found.
struct Loop {
    proxy: Mutex<EventLoopProxy<Command>>,
    monitor: Option<(u32, u32)>,
}

/// The thread was started (at the first question, where there is a display).
static STARTED: AtomicBool = AtomicBool::new(false);
/// What the thread tells once its loop runs.
static LOOP: OnceLock<Loop> = OnceLock::new();
/// The thread still runs: winit panics where the display lacks what it needs (`libxkbcommon-x11`
/// missing, an X server without XInput), and the thread is then gone (its panic only logged).
static ALIVE: AtomicBool = AtomicBool::new(true);

/// Marks the thread gone however it ends, by a panic too.
struct Ended;

impl Drop for Ended {
    fn drop(&mut self) {
        ALIVE.store(false, Ordering::SeqCst);
    }
}

/// The thread's loop, started at the first question and never waited for (review of U10: every
/// plugin window asks at its draw, and a display that does not answer must not hold the screen);
/// none until it runs, where there is no display, or once it is gone.
fn running() -> Option<&'static Loop> {
    if has_display() && !STARTED.swap(true, Ordering::SeqCst) {
        let started = std::thread::Builder::new()
            .name("screen-picture".to_string())
            .spawn(run);
        if started.is_err() {
            ALIVE.store(false, Ordering::SeqCst);
        }
    }
    LOOP.get().filter(|_| ALIVE.load(Ordering::SeqCst))
}

/// The pixels of the monitor; none where no window can be shown (no display, or its thread gone).
pub fn screen_pixels() -> Option<(u32, u32)> {
    running()?.monitor
}

/// `bgra` of `size` shown over the whole monitor.
pub fn show_screen_picture(size: (u32, u32), bgra: Vec<u8>) {
    if let Some(running) = running() {
        tell(running, Command::Show(size, bgra));
    }
}

/// The picture over the monitor taken away (its window destroyed).
pub fn hide_screen_picture() {
    if let Some(running) = LOOP.get() {
        tell(running, Command::Hide);
    }
}

fn tell(running: &Loop, command: Command) {
    if let Ok(proxy) = running.proxy.lock() {
        // The thread gone: nothing to show in.
        let _ = proxy.send_event(command);
    }
}

/// Whether the session has a display to show a window on.
fn has_display() -> bool {
    ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// The thread: winit's loop (one a process, so this thread's for good) until the program ends.
fn run() {
    let _ended = Ended;
    let mut builder = EventLoop::<Command>::with_user_event();
    builder.with_any_thread(true);
    let Ok(event_loop) = builder.build() else {
        return;
    };
    let proxy = event_loop.create_proxy();
    let mut app = App {
        starting: Some(proxy),
        monitor: None,
        picture: None,
        shown: None,
        held: Held::default(),
        pointer: (0.0, 0.0),
        scrolled: 0.0,
    };
    // Its end is the program's.
    let _ = event_loop.run_app(&mut app);
}

/// The window and what paints it.
struct Shown {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct App {
    /// How to tell the loop, published once it runs.
    starting: Option<EventLoopProxy<Command>>,
    /// The monitor whose pixels were told: the window goes over it.
    monitor: Option<MonitorHandle>,
    picture: Option<((u32, u32), Vec<u8>)>,
    shown: Option<Shown>,
    held: Held,
    /// The pointer over the window, in its pixels.
    pointer: (f64, f64),
    /// The wheel's pixels not yet a notch.
    scrolled: f64,
}

impl ApplicationHandler<Command> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(proxy) = self.starting.take() {
            self.monitor =
                (event_loop.primary_monitor()).or_else(|| event_loop.available_monitors().next());
            let monitor = (self.monitor.as_ref())
                .map(|monitor| (monitor.size().width, monitor.size().height))
                .filter(|&(width, height)| width > 0 && height > 0);
            let proxy = Mutex::new(proxy);
            // Set once: this is the only thread that sets it.
            let _ = LOOP.set(Loop { proxy, monitor });
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, command: Command) {
        match command {
            Command::Show(size, bgra) => {
                self.picture = Some((size, bgra));
                if self.shown.is_none() {
                    self.shown = open(event_loop, self.monitor.clone());
                    self.held = Held::default();
                }
                if let Some(shown) = &self.shown {
                    shown.window.request_redraw();
                }
            }
            Command::Hide => {
                self.picture = None;
                self.shown = None;
            }
        }
    }

    fn window_event(&mut self, _event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(shown) = &self.shown else {
            return;
        };
        if shown.window.id() != id {
            return;
        }
        match event {
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(_) => shown.window.request_redraw(),
            // Alt+F4 or the like: as Esc (the plugin's picture closes, U12a).
            WindowEvent::CloseRequested => {
                inject_terminal_bytes(&key_bytes(&WindowKey::Escape, Held::default()));
            }
            WindowEvent::ModifiersChanged(modifiers) => self.held = held_of(modifiers.state()),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state == ElementState::Pressed => {
                if let Some(key) = window_key(&event.logical_key, event.physical_key, self.held) {
                    inject_terminal_bytes(&key_bytes(&key, self.held));
                }
            }
            WindowEvent::CursorMoved { position, .. } => self.pointer = (position.x, position.y),
            WindowEvent::MouseInput { state, button, .. } => self.click(state, button),
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = self.notches(delta);
                if notches != 0 {
                    self.pass_mouse(WindowMouse::Wheel(notches));
                }
            }
            _ => {}
        }
    }
}

impl App {
    /// The picture fitted in the window, black around it.
    fn draw(&mut self) {
        let (Some(shown), Some((size, bgra))) = (self.shown.as_mut(), self.picture.as_ref()) else {
            return;
        };
        let area = shown.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(area.width), NonZeroU32::new(area.height))
        else {
            return;
        };
        if shown.surface.resize(width, height).is_err() {
            return;
        }
        let Ok(mut buffer) = shown.surface.buffer_mut() else {
            return;
        };
        fill(&mut buffer, (area.width, area.height), *size, bgra);
        // Not shown this time: the next draw tries again.
        let _ = buffer.present();
    }

    fn click(&self, state: ElementState, button: MouseButton) {
        let button = match button {
            MouseButton::Left => WindowButton::Left,
            MouseButton::Middle => WindowButton::Middle,
            MouseButton::Right => WindowButton::Right,
            _ => return,
        };
        self.pass_mouse(match state {
            ElementState::Pressed => WindowMouse::Press(button),
            ElementState::Released => WindowMouse::Release(button),
        });
    }

    /// The wheel's turn in notches, away from the user positive; a touchpad's pixels gathered.
    fn notches(&mut self, delta: MouseScrollDelta) -> i32 {
        match delta {
            MouseScrollDelta::LineDelta(_, lines) => whole_notches(f64::from(lines)),
            MouseScrollDelta::PixelDelta(position) => {
                self.scrolled += position.y;
                let notches = (self.scrolled / PIXELS_A_NOTCH).trunc();
                self.scrolled -= notches * PIXELS_A_NOTCH;
                // A few notches at a time.
                notches as i32
            }
        }
    }

    /// `mouse` at the terminal's cell under the pointer (the window's pixels spread over the cells).
    fn pass_mouse(&self, mouse: WindowMouse) {
        let Some(shown) = &self.shown else {
            return;
        };
        let area = shown.window.inner_size();
        let cells = terminal_cells().unwrap_or((80, 25));
        let cell = cell_at(self.pointer, (area.width, area.height), cells);
        inject_terminal_bytes(&mouse_bytes(mouse, cell, self.held));
    }
}

/// The window made over the whole monitor, with the focus; none when the display refuses it.
fn open(event_loop: &ActiveEventLoop, monitor: Option<MonitorHandle>) -> Option<Shown> {
    let attributes = Window::default_attributes()
        .with_title("Nova Commander")
        .with_decorations(false)
        .with_fullscreen(Some(Fullscreen::Borderless(monitor)));
    let window = Rc::new(event_loop.create_window(attributes).ok()?);
    let context = softbuffer::Context::new(Rc::clone(&window)).ok()?;
    let surface = softbuffer::Surface::new(&context, Rc::clone(&window)).ok()?;
    window.focus_window();
    Some(Shown { window, surface })
}

/// The terminal's columns and rows, as its window size tells them (the output's, else the input's).
fn terminal_cells() -> Option<(u16, u16)> {
    use std::os::fd::AsFd;
    let (output, input) = (std::io::stdout(), std::io::stdin());
    [output.as_fd(), input.as_fd()]
        .into_iter()
        .find_map(|fd| rustix::termios::tcgetwinsize(fd).ok())
        .map(|size| (size.ws_col, size.ws_row))
        .filter(|&(columns, rows)| columns > 0 && rows > 0)
}

fn held_of(state: ModifiersState) -> Held {
    Held {
        shift: state.shift_key(),
        ctrl: state.control_key(),
        alt: state.alt_key(),
    }
}

/// A line's turn as whole notches: at least one each way.
fn whole_notches(lines: f64) -> i32 {
    if lines == 0.0 {
        return 0;
    }
    // A wheel turns a few notches at a time.
    let notches = lines.round() as i32;
    if notches == 0 {
        if lines > 0.0 { 1 } else { -1 }
    } else {
        notches
    }
}

/// The key as the terminal knows it: with Ctrl a letter by its place (Ctrl+C in any layout), else
/// what the layout types; the named keys by name.
fn window_key(logical: &Key, physical: PhysicalKey, held: Held) -> Option<WindowKey> {
    if held.ctrl
        && let Some(letter) = latin_letter(physical)
    {
        return Some(WindowKey::Text(letter.to_string()));
    }
    match logical {
        Key::Named(named) => named_key(*named),
        Key::Character(text) => Some(WindowKey::Text(text.to_string())),
        _ => None,
    }
}

/// The Latin letter of a letter key's place (`KeyC`: `c`).
fn latin_letter(physical: PhysicalKey) -> Option<char> {
    let PhysicalKey::Code(code) = physical else {
        return None;
    };
    let name = format!("{code:?}");
    let mut letters = name.strip_prefix("Key")?.chars();
    let letter = letters.next().filter(|_| letters.as_str().is_empty())?;
    Some(letter.to_ascii_lowercase())
}

fn named_key(named: NamedKey) -> Option<WindowKey> {
    const F_KEYS: [NamedKey; 12] = [
        NamedKey::F1,
        NamedKey::F2,
        NamedKey::F3,
        NamedKey::F4,
        NamedKey::F5,
        NamedKey::F6,
        NamedKey::F7,
        NamedKey::F8,
        NamedKey::F9,
        NamedKey::F10,
        NamedKey::F11,
        NamedKey::F12,
    ];
    if let Some(index) = F_KEYS.iter().position(|key| *key == named) {
        return u8::try_from(index + 1).ok().map(WindowKey::F);
    }
    Some(match named {
        NamedKey::ArrowUp => WindowKey::Up,
        NamedKey::ArrowDown => WindowKey::Down,
        NamedKey::ArrowLeft => WindowKey::Left,
        NamedKey::ArrowRight => WindowKey::Right,
        NamedKey::Home => WindowKey::Home,
        NamedKey::End => WindowKey::End,
        NamedKey::PageUp => WindowKey::PageUp,
        NamedKey::PageDown => WindowKey::PageDown,
        NamedKey::Insert => WindowKey::Insert,
        NamedKey::Delete => WindowKey::Delete,
        NamedKey::Enter => WindowKey::Enter,
        NamedKey::Escape => WindowKey::Escape,
        NamedKey::Tab => WindowKey::Tab,
        NamedKey::Backspace => WindowKey::Backspace,
        NamedKey::Space => WindowKey::Text(" ".to_string()),
        _ => return None,
    })
}

/// The terminal's cell (from 0) under `point` of a window of `area` pixels, `cells` spread over it.
fn cell_at(point: (f64, f64), area: (u32, u32), cells: (u16, u16)) -> (u16, u16) {
    let one = |at: f64, pixels: u32, count: u16| {
        let pixels = f64::from(pixels.max(1));
        let count = count.max(1);
        // Within the cells by the clamp.
        let cell = (at.clamp(0.0, pixels - 1.0) * f64::from(count) / pixels) as u16;
        cell.min(count - 1)
    };
    (one(point.0, area.0, cells.0), one(point.1, area.1, cells.1))
}

/// A picture of `size` fitted in `area`, centred, its proportions kept: left, top, width, height.
fn fitted(size: (u32, u32), area: (u32, u32)) -> (u32, u32, u32, u32) {
    let (width, height) = (f64::from(size.0.max(1)), f64::from(size.1.max(1)));
    let (wide, high) = (f64::from(area.0), f64::from(area.1));
    let scale = (wide / width).min(high / height);
    // Within the area by the scale chosen.
    let shown = (
        ((width * scale).round() as u32).min(area.0),
        ((height * scale).round() as u32).min(area.1),
    );
    (
        (area.0 - shown.0) / 2,
        (area.1 - shown.1) / 2,
        shown.0,
        shown.1,
    )
}

/// The window's pixels (`0RGB`, `area` of them): the picture `bgra` of `size` fitted, each pixel the
/// nearest of the picture's, black around it.
fn fill(pixels: &mut [u32], area: (u32, u32), size: (u32, u32), bgra: &[u8]) {
    pixels.fill(0);
    let (left, top, wide, high) = fitted(size, area);
    if size.0 == 0 || size.1 == 0 || wide == 0 || high == 0 {
        return;
    }
    let (width, height) = (u64::from(size.0), u64::from(size.1));
    let columns: Vec<usize> = (0..u64::from(wide))
        .map(|x| (x * width / u64::from(wide)) as usize)
        .collect();
    for y in 0..u64::from(high) {
        let source = (y * height / u64::from(high) * width) as usize * 4;
        let target = (u64::from(top) + y) as usize * area.0 as usize + left as usize;
        let Some(row) = pixels.get_mut(target..target + columns.len()) else {
            return;
        };
        for (pixel, column) in row.iter_mut().zip(&columns) {
            let at = source + column * 4;
            if let Some(&[blue, green, red, _]) = bgra.get(at..at + 4) {
                *pixel = u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue);
            }
        }
    }
}

#[cfg(test)]
#[path = "screen_picture_tests.rs"]
mod tests;
