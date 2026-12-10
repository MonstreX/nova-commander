//! A plugin's own window, its colour roles and the program's viewer and editor on a file (API 17,
//! ADR-0038), on the plugin's thread: the window sent to the program, the thread waiting in it while its
//! handler hears each event the program sends and fills the frames' cells.

use std::ffi::c_void;
use std::sync::mpsc::channel;

use nc_plugin_api::{
    ANSWER_CLOSE, ANSWER_CURSOR, ANSWER_DRAW, ANSWER_PASS, ANSWER_TITLE, CELL_BOLD, CELL_REVERSE,
    CELL_UNDERLINE, COLOR_INDEX, COLOR_KIND, COLOR_RGB, COLOR_ROLE, GRAPHICS_SCREEN,
    GRAPHICS_WINDOW, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOUSE_LEFT, MOUSE_MIDDLE, MOUSE_RIGHT, NcCell,
    NcColorRole, NcPicture, NcStr, NcWindow, NcWindowAnswer, NcWindowEvent, OPEN_FILE_CODE_PAGE,
    OPEN_FILE_EDIT, OPEN_FILE_SAVED, WINDOW_CLOSE, WINDOW_DRAW, WINDOW_INIT, WINDOW_KEY,
    WINDOW_MOUSE, WINDOW_MOUSE_DOUBLE, WINDOW_MOUSE_HWHEEL, WINDOW_MOUSE_MOVE, WINDOW_MOUSE_PRESS,
    WINDOW_MOUSE_RELEASE, WINDOW_MOUSE_WHEEL, WINDOW_RESIZE, WINDOW_TICK, WindowHandler,
};

use super::calls::context;
use super::{HostContext, text};
use crate::plugin_host::Event;
use crate::plugin_host::plugin_window::{
    Cell, CellColor, Frame, MouseAction, OpenFileRequest, Picture, Pixels, WindowEventKind,
    WindowMessage, WindowMouse, WindowReply, WindowRequest,
};

/// The most cells of a frame (a console of 1000 x 1000).
const MOST_CELLS: usize = 1_000_000;
/// The most colour roles read.
const MOST_ROLES: usize = 1000;
/// The most pixels of a picture (8192 x 8192).
const MOST_PIXELS: u64 = 1 << 26;

/// The plugin's handler and its state.
type Handler = (WindowHandler, *mut c_void);

/// `NcHost::window`.
pub unsafe extern "C" fn window(context: *mut c_void, window: *const NcWindow) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { self::context(context) }) else {
        return -1;
    };
    // SAFETY: the plugin hands its window, alive through the call.
    let Some((request, handler)) = (unsafe { window_request(window, &context.folder) }) else {
        context
            .log
            .write("A window the program cannot read: not shown");
        return -1;
    };
    if !context.listens() {
        return -1;
    }
    context.busy.set(false);
    let (talk, heard) = channel();
    let event = Event::Window {
        plugin: context.plugin.clone(),
        request,
        talk,
    };
    if context.events.send(event).is_err() {
        return -1;
    }
    loop {
        match heard.recv() {
            Ok(WindowMessage::Event { kind, reply }) => {
                let answer = handle(context, handler, &kind);
                let close = answer.close;
                let _ = reply.send(answer);
                if close {
                    return 0;
                }
            }
            // The program closes it, or is gone: the handler told, the call ends.
            Ok(WindowMessage::Close) | Err(_) => {
                tell_closed(handler);
                return 0;
            }
        }
    }
}

/// The handler told the program closed the window.
fn tell_closed((handler, state): Handler) {
    let event = raw_event(WINDOW_CLOSE);
    let mut answer = empty_answer();
    // SAFETY: the plugin's own handler and state; the event and the answer live through the call, made
    // on the plugin's thread.
    let _ = unsafe { handler(state, &raw const event, &raw mut answer) };
}

/// The handler called with `kind`: its answer, with the frame's cells for a draw.
fn handle(context: &HostContext, (handler, state): Handler, kind: &WindowEventKind) -> WindowReply {
    let mut event = raw_event(code(kind));
    let mut cells: Vec<NcCell> = Vec::new();
    match kind {
        WindowEventKind::Init { width, height }
        | WindowEventKind::Resize { width, height }
        | WindowEventKind::Draw { width, height, .. } => {
            event.width = u32::from(*width);
            event.height = u32::from(*height);
        }
        WindowEventKind::Key { name, ch } => {
            event.key = NcStr::new(name);
            event.ch = ch.map_or(0, u32::from);
        }
        WindowEventKind::Mouse(mouse) => mouse_into(&mut event, mouse),
        WindowEventKind::Tick => {}
    }
    let mut picture = NcPicture::EMPTY;
    let drawing = match kind {
        WindowEventKind::Draw {
            width,
            height,
            graphics,
            screen,
        } => {
            let count = usize::from(*width) * usize::from(*height);
            if count > MOST_CELLS {
                return WindowReply::default();
            }
            cells = vec![NcCell::BLANK; count];
            event.cells = cells.as_mut_ptr();
            if graphics.cell.0 > 0 && graphics.cell.1 > 0 {
                event.cell_width = u32::from(graphics.cell.0);
                event.cell_height = u32::from(graphics.cell.1);
                event.graphics = graphics.found;
                event.picture = &raw mut picture;
            }
            if let Some((screen_width, screen_height)) = *screen {
                event.screen_width = screen_width;
                event.screen_height = screen_height;
                event.picture = &raw mut picture;
            }
            Some((*width, *height))
        }
        _ => None,
    };
    let mut answer = empty_answer();
    // SAFETY: the plugin's own handler and state; the event, its cells (`width * height` of them) and the
    // answer live through the call, made on the plugin's thread.
    let failed = unsafe { handler(state, &raw const event, &raw mut answer) } != 0;
    if failed {
        context
            .log
            .write("Its window's handler failed: the window closed");
        return WindowReply {
            close: true,
            ..WindowReply::default()
        };
    }
    let mut reply = read_answer(&answer);
    reply.frame = drawing.map(|(width, height)| Frame {
        width,
        height,
        cells: cells.iter().map(cell_of).collect(),
    });
    if let (
        Some(size),
        WindowEventKind::Draw {
            graphics, screen, ..
        },
    ) = (drawing, kind)
    {
        // SAFETY: the plugin's pixels, valid until its next call; read on its thread before it.
        reply.picture = unsafe {
            if picture.protocol == GRAPHICS_SCREEN {
                screen_picture_of(&picture, size, *screen)
            } else {
                picture_of(&picture, size, graphics.cell)
            }
        };
    }
    reply
}

/// The picture a draw put over its cells, its pixels copied; none when there is none, it does not
/// fit the frame `width` x `height`, its pixels are not its cells' (`cell` each: review I8, a picture
/// larger than its cells spilled over the screen) or its protocol is none the program knows (M3).
///
/// # Safety
/// `picture.pixels` must point at `picture.len` bytes valid through the call (when not null).
pub(super) unsafe fn picture_of(
    picture: &NcPicture,
    (width, height): (u16, u16),
    cell: (u16, u16),
) -> Option<Picture> {
    let pixels = u64::from(picture.width) * u64::from(picture.height);
    let fits = |at: u32, cells: u32, side: u16| {
        cells > 0
            && at
                .checked_add(cells)
                .is_some_and(|end| end <= u32::from(side))
    };
    let covers = |pixels: u32, cells: u32, side: u16| {
        u64::from(pixels) == u64::from(cells) * u64::from(side)
    };
    let sound = !picture.pixels.is_null()
        && pixels > 0
        && pixels <= MOST_PIXELS
        && u64::try_from(picture.len).ok() == Some(pixels * 4)
        && fits(picture.x, picture.cols, width)
        && fits(picture.y, picture.rows, height)
        && covers(picture.width, picture.cols, cell.0)
        && covers(picture.height, picture.rows, cell.1)
        && picture.protocol <= GRAPHICS_WINDOW;
    if !sound {
        return None;
    }
    // SAFETY: as the caller promises; `len` checked against the size.
    let bytes = unsafe { std::slice::from_raw_parts(picture.pixels, picture.len) };
    let cell = |value: u32| u16::try_from(value).unwrap_or(u16::MAX);
    Some(Picture {
        at: (cell(picture.x), cell(picture.y)),
        cells: (cell(picture.cols), cell(picture.rows)),
        size: (picture.width, picture.height),
        pixels: Pixels(bytes.into()),
        key: picture.key,
        protocol: picture.protocol,
    })
}

/// A picture over the whole monitor (API 21, U10d), its pixels copied: the monitor's size `screen`
/// exactly, over all the frame's cells; none when the program shows none or the pixels are not its.
///
/// # Safety
/// `picture.pixels` must point at `picture.len` bytes valid through the call (when not null).
pub(super) unsafe fn screen_picture_of(
    picture: &NcPicture,
    (width, height): (u16, u16),
    screen: Option<(u32, u32)>,
) -> Option<Picture> {
    let size = screen.filter(|&size| size == (picture.width, picture.height))?;
    let pixels = u64::from(size.0) * u64::from(size.1);
    let sound = !picture.pixels.is_null()
        && pixels > 0
        && pixels <= MOST_PIXELS
        && u64::try_from(picture.len).ok() == Some(pixels * 4);
    if !sound {
        return None;
    }
    // SAFETY: as the caller promises; `len` checked against the size.
    let bytes = unsafe { std::slice::from_raw_parts(picture.pixels, picture.len) };
    Some(Picture {
        at: (0, 0),
        cells: (width, height),
        size,
        pixels: Pixels(bytes.into()),
        key: picture.key,
        protocol: GRAPHICS_SCREEN,
    })
}

fn code(kind: &WindowEventKind) -> u32 {
    match kind {
        WindowEventKind::Init { .. } => WINDOW_INIT,
        WindowEventKind::Draw { .. } => WINDOW_DRAW,
        WindowEventKind::Key { .. } => WINDOW_KEY,
        WindowEventKind::Mouse(_) => WINDOW_MOUSE,
        WindowEventKind::Resize { .. } => WINDOW_RESIZE,
        WindowEventKind::Tick => WINDOW_TICK,
    }
}

fn raw_event(kind: u32) -> NcWindowEvent {
    NcWindowEvent::of(kind)
}

const fn empty_answer() -> NcWindowAnswer {
    NcWindowAnswer::EMPTY
}

fn mouse_into(event: &mut NcWindowEvent, mouse: &WindowMouse) {
    event.x = i32::from(mouse.x);
    event.y = i32::from(mouse.y);
    event.buttons = (if mouse.left { MOUSE_LEFT } else { 0 })
        | (if mouse.right { MOUSE_RIGHT } else { 0 })
        | (if mouse.middle { MOUSE_MIDDLE } else { 0 });
    event.modifiers = (if mouse.shift { MOD_SHIFT } else { 0 })
        | (if mouse.ctrl { MOD_CTRL } else { 0 })
        | (if mouse.alt { MOD_ALT } else { 0 });
    (event.mouse, event.wheel) = match mouse.action {
        MouseAction::Press => (WINDOW_MOUSE_PRESS, 0),
        MouseAction::Release => (WINDOW_MOUSE_RELEASE, 0),
        MouseAction::Double => (WINDOW_MOUSE_DOUBLE, 0),
        MouseAction::Move => (WINDOW_MOUSE_MOVE, 0),
        MouseAction::Wheel(notches) => (WINDOW_MOUSE_WHEEL, notches),
        MouseAction::HorizontalWheel(notches) => (WINDOW_MOUSE_HWHEEL, notches),
    };
}

/// The answer as the program hears it (its title the plugin's text, valid until its next call).
fn read_answer(answer: &NcWindowAnswer) -> WindowReply {
    let flags = answer.flags;
    let title = (flags & ANSWER_TITLE != 0).then(|| text(answer.title));
    let cursor = (flags & ANSWER_CURSOR != 0).then(|| {
        let x = u16::try_from(answer.cursor_x).ok();
        let y = u16::try_from(answer.cursor_y).ok();
        x.zip(y)
    });
    WindowReply {
        draw: flags & ANSWER_DRAW != 0,
        close: flags & ANSWER_CLOSE != 0,
        pass: flags & ANSWER_PASS != 0,
        tick: (answer.tick > 0).then_some(answer.tick),
        title,
        cursor,
        frame: None,
        picture: None,
    }
}

/// A plugin's cell as the program draws it: a character that is no scalar value is a space.
pub fn cell_of(cell: &NcCell) -> Cell {
    Cell {
        ch: char::from_u32(cell.ch)
            .filter(|&ch| ch != '\0')
            .unwrap_or(' '),
        fg: color_of(cell.fg, 7),
        bg: color_of(cell.bg, 0),
        bold: cell.attrs & CELL_BOLD != 0,
        underline: cell.attrs & CELL_UNDERLINE != 0,
        reverse: cell.attrs & CELL_REVERSE != 0,
    }
}

/// A colour as the ABI gives it; one that is none of its kinds is the console's `fallback`.
fn color_of(color: u32, fallback: u8) -> CellColor {
    let value = color & !COLOR_KIND;
    match color & COLOR_KIND {
        COLOR_RGB => {
            let [_, red, green, blue] = value.to_be_bytes();
            CellColor::Rgb(red, green, blue)
        }
        COLOR_INDEX if value < 16 => CellColor::Index(u8::try_from(value).unwrap_or(fallback)),
        COLOR_ROLE => CellColor::Role(usize::try_from(value).unwrap_or(0)),
        _ => CellColor::Index(fallback),
    }
}

/// The window the plugin handed, read.
///
/// # Safety
/// `window` is null or the plugin's window, alive through the call.
unsafe fn window_request(
    window: *const NcWindow,
    folder: &str,
) -> Option<(WindowRequest, Handler)> {
    // SAFETY: as the function's.
    let window = unsafe { window.as_ref() }?;
    if window.size < size_of::<NcWindow>() {
        return None;
    }
    let request = WindowRequest {
        title: text(window.title),
        help: crate::plugin_host::windows::help_link(folder, &text(window.help)),
    };
    Some((request, (window.handler, window.handler_state)))
}

/// `NcHost::colors`.
pub unsafe extern "C" fn colors(
    context: *mut c_void,
    roles: *const NcColorRole,
    count: usize,
) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { self::context(context) }) else {
        return -1;
    };
    let count = if roles.is_null() {
        0
    } else {
        count.min(MOST_ROLES)
    };
    let roles = (0..count)
        .map(|index| {
            // SAFETY: the plugin hands `count` roles at `roles`, their texts alive through the call.
            let role = unsafe { roles.add(index).read() };
            (text(role.name), text(role.default))
        })
        .collect();
    let event = Event::Colors {
        plugin: context.plugin.clone(),
        roles,
    };
    if context.events.send(event).is_err() {
        return -1;
    }
    0
}

/// `NcHost::open_file`.
pub unsafe extern "C" fn open_file(
    context: *mut c_void,
    path: NcStr,
    title: NcStr,
    how: u32,
    code_page: u32,
    answer: *mut u32,
) -> i32 {
    // SAFETY: the host's own context, handed back by the plugin.
    let Some(context) = (unsafe { self::context(context) }) else {
        return -1;
    };
    let (path, title) = (text(path), text(title));
    if path.is_empty() || !context.listens() {
        return -1;
    }
    context.busy.set(false);
    let request = OpenFileRequest {
        path: path.into(),
        title: (!title.is_empty()).then_some(title),
        edit: how & 0xff == OPEN_FILE_EDIT,
        // The plugin's ANSI and OEM pages as the system numbers them, as `decode`'s.
        code_page: (how & OPEN_FILE_CODE_PAGE != 0)
            .then_some(code_page)
            .and_then(super::open_calls::page_number),
    };
    let (reply, heard) = channel();
    let event = Event::OpenFile {
        plugin: context.plugin.clone(),
        request,
        reply,
    };
    if context.events.send(event).is_err() {
        return -1;
    }
    let Ok(end) = heard.recv() else {
        return -1;
    };
    if !answer.is_null() {
        // SAFETY: the plugin hands room for its answer, or null.
        unsafe { answer.write(if end.saved { OPEN_FILE_SAVED } else { 0 }) };
    }
    0
}

#[cfg(test)]
#[path = "window_calls_tests.rs"]
mod tests;
