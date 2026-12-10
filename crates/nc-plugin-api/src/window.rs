//! A plugin's own window and its view of a file (API 17, ADR-0038): the plugin gives character cells, the
//! program draws them. [`NcHost::window`](crate::NcHost::window) shows a full-screen window of the
//! plugin's, its handler hearing [`NcWindowEvent`]s on the plugin's thread while the call waits;
//! [`NcPlugin::view`](crate::NcPlugin::view) fills the quick view's area with a file as the plugin shows
//! it; [`NcHost::open_file`](crate::NcHost::open_file) opens the program's viewer or editor on a file.

use core::ffi::c_void;

use crate::NcStr;

/// A colour of 24 bits: `COLOR_RGB | 0xRRGGBB`.
pub const COLOR_RGB: u32 = 0x0100_0000;
/// One of the console's 16 colours: `COLOR_INDEX | n`, `n` below 16 (0 black ... 15 white, as FAR's).
pub const COLOR_INDEX: u32 = 0x0200_0000;
/// A colour role the plugin named with [`NcHost::colors`](crate::NcHost::colors): `COLOR_ROLE | n`, `n`
/// the role's index there; its foreground for a cell's `fg`, its background for its `bg`.
pub const COLOR_ROLE: u32 = 0x0300_0000;
/// The bits of a colour's kind.
pub const COLOR_KIND: u32 = 0xff00_0000;

/// [`NcCell::attrs`]: bold.
pub const CELL_BOLD: u32 = 1;
/// Underlined.
pub const CELL_UNDERLINE: u32 = 2;
/// Foreground and background swapped.
pub const CELL_REVERSE: u32 = 4;

/// One character cell. A wide character takes the cell after it too, which is then left out.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NcCell {
    /// A Unicode scalar value (0: a space).
    pub ch: u32,
    pub fg: u32,
    pub bg: u32,
    pub attrs: u32,
}

impl NcCell {
    pub const BLANK: Self = Self {
        ch: b' ' as u32,
        fg: COLOR_INDEX | 7,
        bg: COLOR_INDEX,
        attrs: 0,
    };
}

/// A colour role a plugin names (ADR-0038 §3): `name` as a theme gives it ("dbf.currentField"), its
/// default as a theme's text ("yellow on blue", "#ffcc00 on #000080").
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcColorRole {
    pub name: NcStr,
    pub default: NcStr,
}

/// The window opened (its first event): its size in `width` and `height`.
pub const WINDOW_INIT: u32 = 0;
/// Its cells wanted: `width` * `height` of them at `cells`, row by row, the host's, all blank; the
/// handler fills them.
pub const WINDOW_DRAW: u32 = 1;
/// A key: its name in `key` as a dialog's ("Ctrl+F7", "Shift+Tab", "A"), the character it types in `ch`
/// (0: none).
pub const WINDOW_KEY: u32 = 2;
/// The mouse: the cell `x`, `y`; the buttons held in `buttons` (`MOUSE_*`), what happened in `mouse`
/// (`WINDOW_MOUSE_*`), the wheel's notches in `wheel` (up and right positive).
pub const WINDOW_MOUSE: u32 = 3;
/// The console's size changed to `width`, `height` (a [`WINDOW_DRAW`] follows).
pub const WINDOW_RESIZE: u32 = 4;
/// The tick the handler last asked for.
pub const WINDOW_TICK: u32 = 5;
/// The program closes the window (it ends, or the plugin is unloaded): the handler's answer is not
/// read; the host's call returns.
pub const WINDOW_CLOSE: u32 = 6;

/// [`NcWindowEvent::mouse`]: a button went down.
pub const WINDOW_MOUSE_PRESS: u32 = 0;
/// A button went up.
pub const WINDOW_MOUSE_RELEASE: u32 = 1;
/// A second press of the same button on the same cell in the system's time.
pub const WINDOW_MOUSE_DOUBLE: u32 = 2;
/// The mouse moved (a button held: dragged).
pub const WINDOW_MOUSE_MOVE: u32 = 3;
/// The wheel turned (`wheel` notches; up positive).
pub const WINDOW_MOUSE_WHEEL: u32 = 4;
/// The horizontal wheel (right positive).
pub const WINDOW_MOUSE_HWHEEL: u32 = 5;

/// [`NcWindowEvent::buttons`].
pub const MOUSE_LEFT: u32 = 1;
pub const MOUSE_RIGHT: u32 = 2;
pub const MOUSE_MIDDLE: u32 = 4;

/// [`NcWindowEvent::modifiers`].
pub const MOD_SHIFT: u32 = 1;
pub const MOD_CTRL: u32 = 2;
pub const MOD_ALT: u32 = 4;

/// [`NcWindowEvent::graphics`], [`NcPicture::protocol`]: no pixels (the cells only; for a picture:
/// the protocol the program found).
pub const GRAPHICS_NONE: u32 = 0;
/// Sixel (Windows Terminal, foot, mlterm, mintty, xterm's VT340).
pub const GRAPHICS_SIXEL: u32 = 1;
/// Kitty's graphics protocol (kitty, WezTerm, Ghostty).
pub const GRAPHICS_KITTY: u32 = 2;
/// API 19: a window of the program's own over the classic console's cells (Windows' conhost; FAR's
/// PictureView draws so), the console's own font cell a cell's pixels.
pub const GRAPHICS_WINDOW: u32 = 3;
/// API 21 (U10d), [`NcPicture::protocol`] only: the picture over the whole monitor the program is shown
/// on, in a window of the program's own without frames, over everything while the program is in
/// front; `width` x `height` the monitor's pixels ([`NcWindowEvent::screen_width`]), the cells ignored.
pub const GRAPHICS_SCREEN: u32 = 4;

/// A picture in real pixels over a window's cells (API 18, ADR-0038 §7): `pixels` of `width` *
/// `height` RGBA (`len` bytes, the plugin's, valid until its handler returns) shown over the cells
/// `cols` x `rows` from `x`, `y`; `key` the same while the pixels are (the program writes it again
/// only when it changes); `protocol` `GRAPHICS_*` (none: the one the program found).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcPicture {
    pub x: u32,
    pub y: u32,
    pub cols: u32,
    pub rows: u32,
    pub width: u32,
    pub height: u32,
    pub pixels: *const u8,
    pub len: usize,
    pub key: u64,
    pub protocol: u32,
}

impl NcPicture {
    /// No picture: what the handler finds.
    pub const EMPTY: Self = Self {
        x: 0,
        y: 0,
        cols: 0,
        rows: 0,
        width: 0,
        height: 0,
        pixels: core::ptr::null(),
        len: 0,
        key: 0,
        protocol: GRAPHICS_NONE,
    };
}

/// What happened to a plugin's window.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcWindowEvent {
    /// `WINDOW_*`.
    pub kind: u32,
    pub width: u32,
    pub height: u32,
    /// [`WINDOW_DRAW`]'s cells.
    pub cells: *mut NcCell,
    pub key: NcStr,
    pub ch: u32,
    pub x: i32,
    pub y: i32,
    pub buttons: u32,
    pub mouse: u32,
    pub wheel: i32,
    pub modifiers: u32,
    /// API 18, [`WINDOW_DRAW`]: a cell's size in pixels as a picture is drawn (a host before 18: 0).
    pub cell_width: u32,
    pub cell_height: u32,
    /// The protocol the program found the terminal draws pixels by (`GRAPHICS_*`).
    pub graphics: u32,
    /// [`WINDOW_DRAW`]: the picture the handler may put over its cells (the host's, all zero; null
    /// from a host before 18).
    pub picture: *mut NcPicture,
    /// API 21, [`WINDOW_DRAW`]: the monitor's pixels a [`GRAPHICS_SCREEN`] picture covers; 0 where the
    /// program cannot show one.
    pub screen_width: u32,
    pub screen_height: u32,
}

impl NcWindowEvent {
    /// An event of `kind` with nothing else in it.
    pub const fn of(kind: u32) -> Self {
        Self {
            kind,
            width: 0,
            height: 0,
            cells: core::ptr::null_mut(),
            key: NcStr::EMPTY,
            ch: 0,
            x: 0,
            y: 0,
            buttons: 0,
            mouse: 0,
            wheel: 0,
            modifiers: 0,
            cell_width: 0,
            cell_height: 0,
            graphics: GRAPHICS_NONE,
            picture: core::ptr::null_mut(),
            screen_width: 0,
            screen_height: 0,
        }
    }
}

/// [`NcWindowAnswer::flags`]: the window drawn again (a [`WINDOW_DRAW`] follows).
pub const ANSWER_DRAW: u32 = 1;
/// The window closed; the host's call returns.
pub const ANSWER_CLOSE: u32 = 2;
/// `title` is the console's title from now on.
pub const ANSWER_TITLE: u32 = 4;
/// The cursor shown at `cursor_x`, `cursor_y` (else hidden), from the next frame.
pub const ANSWER_CURSOR: u32 = 8;
/// A key or click the plugin did not take: the program does it as its own (F12, Alt+F9...).
pub const ANSWER_PASS: u32 = 16;

/// The handler's answer to an event.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcWindowAnswer {
    /// `ANSWER_*`.
    pub flags: u32,
    /// The next [`WINDOW_TICK`] in milliseconds; 0: none.
    pub tick: u32,
    /// With [`ANSWER_TITLE`] (the plugin's, valid until its next call).
    pub title: NcStr,
    pub cursor_x: u32,
    pub cursor_y: u32,
}

impl NcWindowAnswer {
    /// The answer before the handler writes it: all zero.
    pub const EMPTY: Self = Self {
        flags: 0,
        tick: 0,
        title: NcStr::EMPTY,
        cursor_x: 0,
        cursor_y: 0,
    };
}

/// A window's handler, on the plugin's thread: `event` (the host's, valid through the call) and the
/// answer to write (all zero before); 0, other when the plugin failed (the window closes).
pub type WindowHandler = unsafe extern "C" fn(
    state: *mut c_void,
    event: *const NcWindowEvent,
    answer: *mut NcWindowAnswer,
) -> i32;

/// A plugin's window ([`NcHost::window`](crate::NcHost::window)).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcWindow {
    /// `size_of::<NcWindow>()`.
    pub size: usize,
    /// None yet; 0.
    pub flags: u32,
    /// Its name in the Screens list (F12) and the console's title until the handler gives one.
    pub title: NcStr,
    pub handler: WindowHandler,
    pub handler_state: *mut c_void,
    /// F1's help topic as a link (`<folder\>Topic`, `:Topic`), as a dialog's; empty: F1 is the
    /// handler's key.
    pub help: NcStr,
}

/// [`NcHost::open_file`](crate::NcHost::open_file)'s ways: the program's viewer.
pub const OPEN_FILE_VIEW: u32 = 0;
/// The program's editor.
pub const OPEN_FILE_EDIT: u32 = 1;
/// With either: the file's code page is `code_page` (else the program's own choice).
pub const OPEN_FILE_CODE_PAGE: u32 = 0x100;
/// [`NcHost::open_file`](crate::NcHost::open_file)'s answer: the editor saved the file at least once.
pub const OPEN_FILE_SAVED: u32 = 1;

/// [`NcPlugin::view`](crate::NcPlugin::view)'s answers: the cells drawn.
pub const VIEW_DRAWN: i32 = 0;
/// Not ready yet: asked again at the program's next tick.
pub const VIEW_NOT_READY: i32 = 1;
/// Not the plugin's file: the program's quick view shows it.
pub const VIEW_PASS: i32 = 2;
/// The cells drawn, and asked again at the program's next tick (API 20, U8b: "Decoding..." while the
/// plugin reads the file elsewhere, then what it shows).
pub const VIEW_DRAWN_MORE: i32 = 3;

/// The quick view's real pixels (API 20, U8b), as a window's draw has them
/// ([`NcWindowEvent::picture`]): a cell's pixels, the protocol the program found (`GRAPHICS_*`) and
/// where the plugin puts its picture over the quick view's cells (the host's, `EMPTY` before; its pixels
/// the plugin's, valid until its next call).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcViewPixels {
    pub cell_width: u32,
    pub cell_height: u32,
    pub graphics: u32,
    pub picture: *mut NcPicture,
}
