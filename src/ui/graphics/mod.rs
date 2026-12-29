//! Real pixels over a plugin's window (API 18, ADR-0038 §7): the protocol the terminal draws them by,
//! told from its environment; the picture a plugin put over its frame sent after the frame's cells, as
//! sixel or kitty's, only while the window is on top and again only when it changed. A sixel picture
//! gone needs the screen drawn anew: its pixels stay until the cells under them are written again. In
//! Windows' classic console (API 19, ADR-0038 §8) a window of the program's own shows the picture over
//! the console's cells, as FAR's PictureView draws.

mod kitty;
mod sixel;

use std::cell::RefCell;
use std::io::{self, Write};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use ratatui::buffer::Buffer;
use ratatui::style::Color;

use crate::app::{App, Screen};
use crate::plugin_host::plugin_window::{
    GRAPHICS_KITTY, GRAPHICS_NONE, GRAPHICS_SCREEN, GRAPHICS_SIXEL, GRAPHICS_WINDOW, Graphics,
    Picture,
};

/// Windows Terminal's sixel cell, whatever its font; the cell taken when the terminal does not say.
const VIRTUAL_CELL: (u16, u16) = (10, 20);
/// The one image id kitty's pictures go by.
const ID: u32 = 1;

/// What the terminal draws pixels by, told by `var` (its environment) and `cell`, a cell's pixels as
/// the terminal reports them; `shown_by` what the system tells of the console's window: false when it
/// is not Windows Terminal's though `WT_SESSION` was inherited (review I9: a console started from a
/// terminal's tab showed a blank window), true when it is though nothing set that (a new console after a
/// detach), none when it cannot tell; `console` the classic console's
/// font cell where the program shows in one (a window of its own then draws the pixels, unless the
/// environment names a terminal that draws them).
pub fn detect(
    var: &dyn Fn(&str) -> Option<String>,
    cell: Option<(u16, u16)>,
    shown_by: Option<bool>,
    console: Option<(u16, u16)>,
) -> Graphics {
    let has = |name: &str| var(name).is_some_and(|value| !value.is_empty());
    let program = var("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase();
    let term = var("TERM").unwrap_or_default().to_ascii_lowercase();
    let kitty = has("KITTY_WINDOW_ID")
        || has("GHOSTTY_RESOURCES_DIR")
        || matches!(term.as_str(), "xterm-kitty" | "xterm-ghostty")
        || matches!(program.as_str(), "wezterm" | "ghostty");
    let windows_terminal = shown_by.unwrap_or_else(|| has("WT_SESSION"));
    let sixel = windows_terminal
        || term.starts_with("foot")
        || term.starts_with("mlterm")
        || program == "mintty";
    let found = if kitty {
        GRAPHICS_KITTY
    } else if sixel {
        GRAPHICS_SIXEL
    } else if let Some(cell) = console.filter(|&(width, height)| width > 0 && height > 0) {
        return Graphics {
            cell,
            found: GRAPHICS_WINDOW,
        };
    } else {
        GRAPHICS_NONE
    };
    let reported = cell.filter(|&(width, height)| width > 0 && height > 0);
    let cell = match reported {
        Some(cell) if !windows_terminal || kitty => cell,
        _ => VIRTUAL_CELL,
    };
    Graphics { cell, found }
}

/// Where a picture goes: its key, its first cell on the screen, its cells, the protocol, the screen's
/// size, the colour under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    key: u64,
    at: (u16, u16),
    cells: (u16, u16),
    protocol: u32,
    screen: (u16, u16),
    backdrop: [u8; 3],
}

/// The picture to show after a draw, and where.
#[derive(Debug, Clone)]
pub struct Wanted {
    picture: Picture,
    place: Place,
}

/// One of the console's 16 colours as FAR's classic palette gives it.
fn classic(index: usize) -> [u8; 3] {
    const TABLE: [[u8; 3]; 16] = [
        [0, 0, 0],
        [0, 0, 128],
        [0, 128, 0],
        [0, 128, 128],
        [128, 0, 0],
        [128, 0, 128],
        [128, 128, 0],
        [192, 192, 192],
        [128, 128, 128],
        [0, 0, 255],
        [0, 255, 0],
        [0, 255, 255],
        [255, 0, 0],
        [255, 0, 255],
        [255, 255, 0],
        [255, 255, 255],
    ];
    TABLE.get(index).copied().unwrap_or([0, 0, 0])
}

/// A cell's background as RGB (a named one by FAR's classic palette).
fn rgb_of(color: Color) -> [u8; 3] {
    let named = [
        Color::Black,
        Color::Blue,
        Color::Green,
        Color::Cyan,
        Color::Red,
        Color::Magenta,
        Color::Yellow,
        Color::Gray,
        Color::DarkGray,
        Color::LightBlue,
        Color::LightGreen,
        Color::LightCyan,
        Color::LightRed,
        Color::LightMagenta,
        Color::LightYellow,
        Color::White,
    ];
    match color {
        Color::Rgb(red, green, blue) => [red, green, blue],
        Color::Indexed(index) => classic(usize::from(index)),
        other => named
            .iter()
            .position(|&color| color == other)
            .map_or([0, 0, 0], classic),
    }
}

/// The picture of the plugin's window on top, with the screen `buffer` just drawn; none when the window
/// is not on top (a menu, a dialog, a task's or a waiting window over it), has no picture or its frame
/// is not of the screen's size.
pub fn wanted(app: &App, buffer: &Buffer) -> Option<Wanted> {
    let covered = app.overlay.is_some() || app.shown_task.is_some() || app.held_window().is_some();
    if covered {
        return None;
    }
    let screen = (buffer.area.width, buffer.area.height);
    let (picture, origin, found) = match &app.screen {
        Screen::Plugin(window) => {
            let picture = window.picture.as_ref()?;
            let frame = window.frame.as_ref()?;
            let top = u16::from(app.status_row_shown() && screen.1 > 1);
            if (frame.width, frame.height) != (screen.0, screen.1 - top) {
                return None;
            }
            (picture, (0, top), window.graphics.found)
        }
        // Review U8: the command line's completion list rises over the panels, not as an overlay.
        Screen::Panels if app.completion.as_ref().is_some_and(|list| list.is_shown()) => {
            return None;
        }
        Screen::Panels => quick_view_picture(app)?,
        _ => return None,
    };
    let protocol = match picture.protocol {
        GRAPHICS_NONE => found,
        given => given,
    };
    if protocol == GRAPHICS_NONE {
        return None;
    }
    let at = (picture.at.0 + origin.0, picture.at.1 + origin.1);
    let backdrop = buffer.cell(at).map_or([0, 0, 0], |cell| rgb_of(cell.bg));
    Some(Wanted {
        picture: picture.clone(),
        place: Place {
            key: picture.key,
            at,
            cells: picture.cells,
            protocol,
            screen,
            backdrop,
        },
    })
}

/// The quick view's picture in real pixels (API 20, U8b), its frame's first cell on the screen and the
/// protocol found: the plugin's frame drawn inside the quick view's frame, above its separator and name
/// (`ui::quick_view`'s rows), of the size it was drawn for.
fn quick_view_picture(app: &App) -> Option<(&Picture, (u16, u16), u32)> {
    let view = app.quick_view.as_ref()?;
    let crate::app::Showing::Plugin { shown, .. } = &view.shown.as_ref()?.what else {
        return None;
    };
    let picture = shown.picture.as_ref()?;
    let frame = shown.frame.as_ref()?;
    let area = app.mouse.areas[view.side.index()].as_ref()?;
    let rows = (area.width.saturating_sub(2), area.height.saturating_sub(4));
    if (frame.width, frame.height) != rows {
        return None;
    }
    let found = app.plugin_windows.graphics.found;
    Some((picture, (area.x + 1, area.y + 1), found))
}

/// A picture's rows of pixels shown when its last cell row is the screen's last: sixel's cursor moving
/// below the picture would scroll the screen, so that row is left out, and the rows end at a band of
/// six (sixel's last band would reach into it); counted in u64 (review I8: a tall picture overflowed).
fn sixel_rows(place: &Place, height: u32) -> u32 {
    let (_, rows) = place.cells;
    if u32::from(place.at.1) + u32::from(rows) < u32::from(place.screen.1) {
        return height;
    }
    let kept = u64::from(height) * u64::from(rows.saturating_sub(1)) / u64::from(rows.max(1));
    u32::try_from(kept / 6 * 6).unwrap_or(0)
}

/// Whether two places cover the same cells of the same screen in the same protocol (an animation's
/// frames do).
fn same_spot(one: &Place, other: &Place) -> bool {
    (one.at, one.cells, one.protocol, one.screen)
        == (other.at, other.cells, other.protocol, other.screen)
}

/// Whether escapes encoded for `kept` show `place` (the same pixels, cells, protocol, backdrop and
/// rows).
fn encoded_for(kept: &Place, place: &Place) -> bool {
    (kept.key, kept.cells, kept.protocol, kept.backdrop)
        == (place.key, place.cells, place.protocol, place.backdrop)
        && sixel_rows(kept, 1 << 16) == sixel_rows(place, 1 << 16)
}

thread_local! {
    /// The tests' console pictures: each shown's first cell, none for one taken away.
    static CONSOLE_PICTURES: RefCell<Vec<Option<(u16, u16)>>> = const { RefCell::new(Vec::new()) };
}

/// The console pictures shown and taken away so far on this thread (the tests').
#[cfg(test)]
fn console_pictures() -> Vec<Option<(u16, u16)>> {
    CONSOLE_PICTURES.with(|kept| kept.borrow().clone())
}

/// `rgba` laid over `backdrop` as the console window's pixels: blue, green, red and a byte left.
fn bgra_over(rgba: &[u8], backdrop: [u8; 3]) -> Vec<u8> {
    let mut bgra = Vec::with_capacity(rgba.len());
    for pixel in rgba.as_chunks::<4>().0 {
        let alpha = u16::from(pixel[3]);
        let over = |colour: u8, under: u8| {
            let mixed = (u16::from(colour) * alpha + u16::from(under) * (255 - alpha) + 127) / 255;
            u8::try_from(mixed).unwrap_or(u8::MAX)
        };
        bgra.extend_from_slice(&[
            over(pixel[2], backdrop[2]),
            over(pixel[1], backdrop[1]),
            over(pixel[0], backdrop[0]),
            0,
        ]);
    }
    bgra
}

/// Whether pictures of `protocol` go in a window of the program's own, not in the terminal's escapes.
fn own_window(protocol: u32) -> bool {
    matches!(protocol, GRAPHICS_WINDOW | GRAPHICS_SCREEN)
}

/// `wanted` shown in the program's window of `protocol` (over the classic console, over the whole
/// monitor: U10d), or that picture taken away (the tests only count them: no window is made).
fn own_picture(protocol: u32, wanted: Option<&Wanted>) {
    if cfg!(test) {
        let at = wanted.map(|wanted| wanted.place.at);
        CONSOLE_PICTURES.with(|kept| kept.borrow_mut().push(at));
        return;
    }
    use crate::platform::process::{
        hide_console_picture, hide_screen_picture, show_console_picture, show_screen_picture,
    };
    match (wanted, protocol) {
        (Some(wanted), GRAPHICS_SCREEN) => show_screen_picture(
            wanted.picture.size,
            bgra_over(&wanted.picture.pixels.0, [0, 0, 0]),
        ),
        (Some(wanted), _) => show_console_picture(
            wanted.place.at,
            wanted.place.cells,
            wanted.picture.size,
            bgra_over(&wanted.picture.pixels.0, wanted.place.backdrop),
        ),
        (None, GRAPHICS_SCREEN) => hide_screen_picture(),
        (None, _) => hide_console_picture(),
    }
}

/// The escapes of `picture` at `place`.
fn escapes(picture: &Picture, place: &Place) -> Vec<u8> {
    let (width, height) = picture.size;
    if place.protocol == GRAPHICS_KITTY {
        return kitty::encode(picture.size, &picture.pixels.0, place.cells, ID);
    }
    let rows = sixel_rows(place, height);
    let len = usize::try_from(u64::from(width) * u64::from(rows) * 4).unwrap_or(0);
    let shown = picture.pixels.0.get(..len).unwrap_or(&[]);
    let size = (
        usize::try_from(width).unwrap_or(0),
        usize::try_from(rows).unwrap_or(0),
    );
    sixel::encode(size, shown, place.backdrop)
}

/// The picture shown, the escapes of the last one encoded, and an animation's next one being encoded
/// on a thread of its own.
#[derive(Debug, Default)]
pub struct Painter {
    shown: Option<Place>,
    encoded: Option<(Place, Vec<u8>)>,
    working: Option<(Place, Receiver<Vec<u8>>)>,
}

impl Painter {
    /// An animation's next picture encoded meanwhile: true when the screen should be drawn again to
    /// show it.
    pub fn ready(&mut self) -> bool {
        let Some((place, answer)) = &self.working else {
            return false;
        };
        match answer.try_recv() {
            Ok(bytes) => {
                self.encoded = Some((*place, bytes));
                self.working = None;
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.working = None;
                false
            }
        }
    }

    /// `wanted` shown on `out`; true when the screen must be cleared and drawn again first (a sixel
    /// picture going away or moving), after which this is called again. An animation's next picture
    /// over the one shown is encoded on a thread of its own, the one shown staying meanwhile (review
    /// M11: each frame was encoded on the UI thread); the frames go at the encoder's pace.
    pub fn paint(&mut self, wanted: Option<&Wanted>, out: &mut dyn Write) -> io::Result<bool> {
        let place = wanted.map(|wanted| wanted.place);
        if place == self.shown {
            return Ok(false);
        }
        // The program's own windows (over the classic console, over the whole monitor): shown or
        // taken away, the screen's cells never touched.
        if let Some(shown) = self.shown.filter(|shown| own_window(shown.protocol))
            && place.is_none_or(|place| place.protocol != shown.protocol)
        {
            own_picture(shown.protocol, None);
            self.shown = None;
        }
        if let Some(wanted) = wanted.filter(|wanted| own_window(wanted.place.protocol)) {
            own_picture(wanted.place.protocol, Some(wanted));
            self.shown = Some(wanted.place);
            return Ok(false);
        }
        if let (Some(wanted), Some(shown)) = (wanted, self.shown)
            && same_spot(&shown, &wanted.place)
            && !(self.encoded.as_ref()).is_some_and(|(kept, _)| encoded_for(kept, &wanted.place))
        {
            self.encode_aside(wanted);
            // One encoded meanwhile and not shown yet: shown now, though a later one is wanted.
            if let Some((kept, bytes)) = &self.encoded
                && *kept != shown
                && same_spot(kept, &wanted.place)
            {
                let (kept, bytes) = (*kept, bytes.clone());
                self.write_at(kept, &bytes, out)?;
            }
            return Ok(false);
        }
        if let Some(shown) = self.shown {
            let moved = place.is_none_or(|place| {
                (place.at, place.cells, place.protocol, place.screen)
                    != (shown.at, shown.cells, shown.protocol, shown.screen)
            });
            if shown.protocol == GRAPHICS_SIXEL && moved {
                self.shown = None;
                return Ok(true);
            }
            if shown.protocol == GRAPHICS_KITTY {
                out.write_all(&kitty::delete(ID))?;
            }
            self.shown = None;
        }
        let Some(wanted) = wanted else {
            out.flush()?;
            return Ok(false);
        };
        let bytes = self.encode(wanted);
        self.write_at(wanted.place, &bytes, out)?;
        Ok(false)
    }

    /// The escapes `bytes` written at `place`'s cell, the cursor kept; that picture shown.
    fn write_at(&mut self, place: Place, bytes: &[u8], out: &mut dyn Write) -> io::Result<()> {
        let (x, y) = place.at;
        write!(out, "\x1b7\x1b[{};{}H", y + 1, x + 1)?;
        out.write_all(bytes)?;
        out.write_all(b"\x1b8")?;
        out.flush()?;
        self.shown = Some(place);
        Ok(())
    }

    /// The escapes of `wanted`, encoded anew only when its key, cells, protocol or backdrop changed.
    fn encode(&mut self, wanted: &Wanted) -> Vec<u8> {
        if let Some((kept, bytes)) = &self.encoded
            && encoded_for(kept, &wanted.place)
        {
            return bytes.clone();
        }
        let bytes = escapes(&wanted.picture, &wanted.place);
        self.encoded = Some((wanted.place, bytes.clone()));
        bytes
    }

    /// `wanted` encoded on a thread of its own, unless it is already, or another one still is (when
    /// that one is ready the screen is drawn again and the latest wanted asked then).
    fn encode_aside(&mut self, wanted: &Wanted) {
        if self.working.is_some() {
            return;
        }
        let (picture, place) = (wanted.picture.clone(), wanted.place);
        let (reply, answer) = channel();
        let started = std::thread::Builder::new()
            .name("picture-encoder".to_string())
            .spawn(move || {
                let _ = reply.send(escapes(&picture, &place));
            });
        if started.is_ok() {
            self.working = Some((place, answer));
        }
    }
}

#[cfg(test)]
#[path = "graphics_tests.rs"]
mod tests;
