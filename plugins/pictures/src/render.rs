//! A frame of a picture drawn in character cells (ADR-0038): each cell two pixels high, the upper half
//! block in the upper pixel's colour on the lower one's, 24 bits each; a pixel outside the picture or
//! transparent shows the background role. A picture drawn smaller than its pixels averages the ones
//! each cell's half covers (up to 4 x 4 of them), a larger one repeats them.

use nc_plugin_sdk::{Color, Frame as Cells, Style};

use crate::decode::Frame;
use crate::view::View;

/// The background's colour role (PictureView's background colour, ADR-0038 §3).
pub const BACKGROUND: usize = 0;

/// The title line's (the window not full screen) and the quick view's lines' colour roles: its first
/// line's, the others', the line above them.
pub const TITLE_LINE: usize = 1;
pub const QUICK_FIRST: usize = 2;
pub const QUICK_TEXT: usize = 3;
pub const QUICK_FRAME: usize = 4;

/// The colour roles.
pub const COLORS: [(&str, &str); 5] = [
    ("background", "black on black"),
    ("title", "black on cyan"),
    ("quick_first", "yellow on blue"),
    ("quick_text", "lightcyan on blue"),
    ("quick_frame", "lightcyan on blue"),
];

/// How many samples a side of a pixel's area takes at most when the picture is drawn smaller.
const SAMPLES: u32 = 4;

/// Where the picture lies in its area: its zoom and its top left corner.
#[derive(Debug, Clone, Copy)]
pub struct Placing {
    zoom: f64,
    left: f64,
    top: f64,
}

impl Placing {
    pub fn of(frame: &Frame, view: &View) -> Self {
        let size = (frame.width, frame.height);
        let ((left, top), _) = view.placed(size);
        Self {
            zoom: view.zoom_of(size),
            left,
            top,
        }
    }
}

/// The colour of the area's pixel `x`, `y` (`None`: the background): the picture's pixels under it.
pub fn sample(frame: &Frame, view: &View, x: u32, y: u32) -> Option<[u8; 3]> {
    sample_at(frame, Placing::of(frame, view), x, y)
}

/// [`sample`] with the picture's place found once: a cell's half shows a pixel at least half opaque.
pub fn sample_at(frame: &Frame, placing: Placing, x: u32, y: u32) -> Option<[u8; 3]> {
    let [red, green, blue, alpha] = sample_rgba_at(frame, placing, x, y)?;
    (alpha >= 128).then_some([red, green, blue])
}

/// The area's pixel `x`, `y` with its opacity (the real pixels' drawing lays it over what is under it,
/// U8f: a half transparent pixel shows half): the picture's pixels under it averaged, their colours by
/// their opacity; `None` outside the picture or wholly transparent.
pub fn sample_rgba_at(frame: &Frame, placing: Placing, x: u32, y: u32) -> Option<[u8; 4]> {
    let Placing { zoom, left, top } = placing;
    let from = |at: u32, start: f64| (f64::from(at) - start) / zoom;
    let (x0, y0) = (from(x, left), from(y, top));
    let (x1, y1) = (from(x + 1, left), from(y + 1, top));
    if x1 <= 0.0 || y1 <= 0.0 || x0 >= f64::from(frame.width) || y0 >= f64::from(frame.height) {
        return None;
    }
    let steps = |span: f64| (span.ceil() as u32).clamp(1, SAMPLES);
    let (nx, ny) = (steps(x1 - x0), steps(y1 - y0));
    let mut sum = [0u32; 4];
    let mut count = 0;
    for j in 0..ny {
        let py = y0 + (y1 - y0) * (f64::from(j) + 0.5) / f64::from(ny);
        for i in 0..nx {
            let px = x0 + (x1 - x0) * (f64::from(i) + 0.5) / f64::from(nx);
            if px < 0.0 || py < 0.0 || px >= f64::from(frame.width) || py >= f64::from(frame.height)
            {
                continue;
            }
            let [red, green, blue, alpha] = frame.pixel(px as u32, py as u32).map(u32::from);
            sum[0] += red * alpha;
            sum[1] += green * alpha;
            sum[2] += blue * alpha;
            sum[3] += alpha;
            count += 1;
        }
    }
    if count == 0 || sum[3] == 0 {
        return None;
    }
    let alpha = sum[3];
    let channel = |total: u32| u8::try_from((total / alpha).min(255)).unwrap_or(255);
    let opacity = u8::try_from(alpha / count).unwrap_or(255);
    Some([channel(sum[0]), channel(sum[1]), channel(sum[2]), opacity])
}

fn rgb([red, green, blue]: [u8; 3]) -> Color {
    Color::Rgb(red, green, blue)
}

/// The cell of an upper and a lower pixel.
pub fn cell(upper: Option<[u8; 3]>, lower: Option<[u8; 3]>) -> (char, Style) {
    let back = Color::Role(BACKGROUND);
    match (upper, lower) {
        (None, None) => (' ', Style::new(back, back)),
        (Some(up), None) => ('▀', Style::new(rgb(up), back)),
        (None, Some(down)) => ('▄', Style::new(rgb(down), back)),
        (Some(up), Some(down)) if up == down => (' ', Style::new(rgb(up), rgb(up))),
        (Some(up), Some(down)) => ('▀', Style::new(rgb(up), rgb(down))),
    }
}

/// `frame` drawn by `view` into the cells' rows `top..top + rows` (the view's area: the cells' width,
/// twice the rows).
pub fn draw(frame: &Frame, view: &View, cells: &mut Cells<'_>, top: u16, rows: u16) {
    let placing = Placing::of(frame, view);
    for row in 0..rows {
        let y = u32::from(row) * 2;
        for column in 0..cells.width {
            let x = u32::from(column);
            let upper = sample_at(frame, placing, x, y);
            let lower = sample_at(frame, placing, x, y + 1);
            let (ch, style) = cell(upper, lower);
            cells.put(column, top + row, ch, style);
        }
    }
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
