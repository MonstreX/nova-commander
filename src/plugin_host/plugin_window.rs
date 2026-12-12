//! A plugin's own window and the files it opens in the program's viewer and editor (API 17, ADR-0038), as
//! the program hears them: plain data, the plugin's cells read off its buffer on its thread.

use std::path::PathBuf;
use std::sync::mpsc::Sender;

pub use nc_plugin_api::{
    GRAPHICS_KITTY, GRAPHICS_NONE, GRAPHICS_SCREEN, GRAPHICS_SIXEL, GRAPHICS_WINDOW,
};

#[cfg(any(target_os = "linux", test))]
use crate::platform::input::TerminalReport;

/// A colour of a plugin's cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellColor {
    Rgb(u8, u8, u8),
    /// One of the console's 16, as FAR numbers them.
    Index(u8),
    /// The plugin's colour role `n` ([`Event::Colors`](super::Event::Colors)).
    Role(usize),
}

/// One character cell of a plugin's frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: CellColor,
    pub bg: CellColor,
    pub bold: bool,
    pub underline: bool,
    pub reverse: bool,
}

impl Cell {
    pub const BLANK: Self = Self {
        ch: ' ',
        fg: CellColor::Index(7),
        bg: CellColor::Index(0),
        bold: false,
        underline: false,
        reverse: false,
    };
}

/// What a plugin drew: `width` * `height` cells, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u16,
    pub height: u16,
    pub cells: Vec<Cell>,
}

impl Frame {
    /// The cell at `x`, `y`; blank outside.
    pub fn cell(&self, x: u16, y: u16) -> Cell {
        if x >= self.width || y >= self.height {
            return Cell::BLANK;
        }
        let at = usize::from(y) * usize::from(self.width) + usize::from(x);
        self.cells.get(at).copied().unwrap_or(Cell::BLANK)
    }
}

/// What a window may show in real pixels (API 18, ADR-0038 §7): a cell's size in pixels and the protocol
/// the program found the terminal draws them by (`GRAPHICS_*`); a cell of 0 x 0: none at all.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Graphics {
    pub cell: (u16, u16),
    pub found: u32,
}

/// U12b: what the terminal answered of itself so far (Linux asks it as the input begins): whether its
/// sixel was taken from its answer, the cell it told.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Answers {
    sixel: bool,
    cell: Option<(u16, u16)>,
}

#[cfg(any(target_os = "linux", test))]
impl Graphics {
    /// The terminal's answer taken: sixel where its environment named no protocol (GNOME Terminal's and
    /// Ptyxis' VTE, Konsole, xterm as a VT340 name none), drawn at the cell it tells, whichever answer
    /// comes first; whether what pictures are drawn by changed.
    pub fn answered(&mut self, answers: &mut Answers, report: TerminalReport) -> bool {
        let before = *self;
        match report {
            TerminalReport::Sixel if self.found == GRAPHICS_NONE => {
                self.found = GRAPHICS_SIXEL;
                answers.sixel = true;
            }
            TerminalReport::Sixel => {}
            TerminalReport::Cell(width, height) => answers.cell = Some((width, height)),
        }
        if answers.sixel
            && let Some(cell) = answers.cell
        {
            self.cell = cell;
        }
        *self != before
    }
}

/// A picture's pixels, RGBA (shown in a debug print by their length only).
#[derive(Clone, PartialEq, Eq)]
pub struct Pixels(pub std::sync::Arc<[u8]>);

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pixels({} bytes)", self.0.len())
    }
}

/// A plugin's picture in real pixels over its window's cells: `size` RGBA over `cells` from `at`; `key`
/// the same while the pixels are; `protocol` `GRAPHICS_*` (none: the one found).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub at: (u16, u16),
    pub cells: (u16, u16),
    pub size: (u32, u32),
    pub pixels: Pixels,
    pub key: u64,
    pub protocol: u32,
}

/// The mouse as a plugin's window hears it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Double,
    Move,
    Wheel(i32),
    HorizontalWheel(i32),
}

/// A mouse event at a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowMouse {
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

/// What happened to a plugin's window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowEventKind {
    Init {
        width: u16,
        height: u16,
    },
    Draw {
        width: u16,
        height: u16,
        graphics: Graphics,
        /// The monitor's pixels a picture over the whole monitor covers (API 21, U10d); none where the
        /// program cannot show one.
        screen: Option<(u32, u32)>,
    },
    /// A key by its name as a dialog's, and the character it types.
    Key {
        name: String,
        ch: Option<char>,
    },
    Mouse(WindowMouse),
    Resize {
        width: u16,
        height: u16,
    },
    Tick,
}

/// The handler's answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowReply {
    pub draw: bool,
    pub close: bool,
    /// The key or click left to the program.
    pub pass: bool,
    /// The next tick in milliseconds.
    pub tick: Option<u32>,
    pub title: Option<String>,
    /// The cursor shown at this cell (else hidden); `Some(None)`: hidden from now on.
    pub cursor: Option<Option<(u16, u16)>>,
    /// The cells of a [`WindowEventKind::Draw`].
    pub frame: Option<Frame>,
    /// The picture over them.
    pub picture: Option<Picture>,
}

/// The program to the plugin's thread waiting in its window.
#[derive(Debug)]
pub enum WindowMessage {
    Event {
        kind: WindowEventKind,
        reply: Sender<WindowReply>,
    },
    /// The program closes it.
    Close,
}

/// A plugin's window asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowRequest {
    pub title: String,
    /// F1's help topic as a link; none: F1 is the plugin's.
    pub help: Option<String>,
}

/// The program's viewer or editor on a file, asked by a plugin (FAR's modal `Viewer` / `Editor`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenFileRequest {
    pub path: PathBuf,
    /// Its name in the window (none: the file's).
    pub title: Option<String>,
    pub edit: bool,
    pub code_page: Option<u32>,
}

/// How it ended: the editor saved it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpenFileEnd {
    pub saved: bool,
}
