//! How a picture lies in its area (PictureView's `ZoomAuto`, `Zoom`, `ViewCenter`): fitted, filling
//! it, or zoomed (100% one picture pixel a half cell); its centre moved from the area's by scrolling,
//! a picture smaller than the area kept in its middle. The area is in half cells: a cell is two pixels
//! high (the upper half block, ADR-0038).

/// PictureView's zoom levels (1% to 10000%).
pub const LEVELS: [f64; 27] = [
    0.01,
    0.015_625,
    0.023_437_5,
    0.031_25,
    0.046_875,
    0.062_5,
    0.093_75,
    0.125,
    0.187_5,
    0.25,
    0.375,
    0.5,
    0.75,
    1.0,
    1.5,
    2.0,
    3.0,
    4.0,
    6.0,
    8.0,
    12.0,
    16.0,
    20.0,
    30.0,
    50.0,
    70.0,
    100.0,
];

use crate::config::MouseZoom;

/// The automatic zoom (PictureView's `ZA_FIT`, `ZA_FILL`), or none: the zoom set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auto {
    /// The whole picture in the area.
    Fit,
    /// The area full of the picture.
    Fill,
    /// The zoom set (100% or a level).
    Off,
}

/// The picture's place in its area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub auto: Auto,
    /// The zoom when not automatic.
    pub zoom: f64,
    /// The picture's centre from the area's, in pixels (right and down positive).
    pub center: (f64, f64),
    /// The area in pixels: cells wide, twice the cells high.
    pub area: (u32, u32),
    /// The automatic zoom's least and most (PictureView's "Minimal size", "Maximal size").
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// The picture may leave the area (PictureView's "Free positioning").
    pub free: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            auto: Auto::Fit,
            zoom: 1.0,
            center: (0.0, 0.0),
            area: (80, 50),
            min: None,
            max: None,
            free: false,
        }
    }
}

impl View {
    /// The zoom a `width` x `height` picture is drawn at.
    pub fn zoom_of(&self, (width, height): (u32, u32)) -> f64 {
        let (area_w, area_h) = (f64::from(self.area.0), f64::from(self.area.1));
        let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
        let auto = match self.auto {
            Auto::Fit => (area_w / w).min(area_h / h),
            Auto::Fill => (area_w / w).max(area_h / h),
            Auto::Off => return self.zoom,
        };
        let auto = self.min.map_or(auto, |min| auto.max(min));
        self.max.map_or(auto, |max| auto.min(max))
    }

    /// Zoomed by the wheel to `zoom` about the area's pixel `point` as the mouse's zoom mode says.
    pub fn zoom_at(&mut self, zoom: f64, point: (f64, f64), mode: MouseZoom, size: (u32, u32)) {
        let old = self.zoom_of(size);
        let from_middle = (
            point.0 - f64::from(self.area.0) / 2.0,
            point.1 - f64::from(self.area.1) / 2.0,
        );
        // The picture's point under the cursor, from its centre, in the old zoom.
        let under = (from_middle.0 - self.center.0, from_middle.1 - self.center.1);
        self.set_zoom(zoom, size);
        let now = self.zoom_of(size) / old.max(f64::MIN_POSITIVE);
        self.center = match mode {
            MouseZoom::ToCenter => self.center,
            MouseZoom::CenterPoint => (-under.0 * now, -under.1 * now),
            MouseZoom::HoldPoint => (from_middle.0 - under.0 * now, from_middle.1 - under.1 * now),
        };
        self.clamp(size);
    }

    /// The picture's top left corner in the area, in pixels, and its drawn size.
    pub fn placed(&self, size: (u32, u32)) -> ((f64, f64), (f64, f64)) {
        let zoom = self.zoom_of(size);
        let drawn = (f64::from(size.0) * zoom, f64::from(size.1) * zoom);
        let left = (f64::from(self.area.0) - drawn.0) / 2.0 + self.center.0;
        let top = (f64::from(self.area.1) - drawn.1) / 2.0 + self.center.1;
        ((left, top), drawn)
    }

    /// The centre kept so the picture covers the area where it can (a smaller one in the middle).
    pub fn clamp(&mut self, size: (u32, u32)) {
        let (_, drawn) = self.placed(size);
        let free = self.free;
        // Free: until the picture's edge is at the area's other edge.
        let limit = |drawn: f64, area: u32| {
            if free {
                (drawn + f64::from(area)) / 2.0
            } else {
                ((drawn - f64::from(area)) / 2.0).max(0.0)
            }
        };
        let (x, y) = (limit(drawn.0, self.area.0), limit(drawn.1, self.area.1));
        self.center = (self.center.0.clamp(-x, x), self.center.1.clamp(-y, y));
    }

    /// Scrolled a sixteenth of the area (PictureView's arrows): `dx`, `dy` of -1, 0 or 1, the picture
    /// moving the other way; whether it moved.
    pub fn scroll(&mut self, (dx, dy): (i32, i32), size: (u32, u32)) -> bool {
        let before = self.center;
        let step = (
            f64::from(self.area.0 / 16).max(1.0),
            f64::from(self.area.1 / 16).max(1.0),
        );
        self.center.0 -= f64::from(dx) * step.0;
        self.center.1 -= f64::from(dy) * step.1;
        self.clamp(size);
        self.center != before
    }

    /// Moved by `dx`, `dy` pixels (the mouse dragging it).
    pub fn drag(&mut self, (dx, dy): (f64, f64), size: (u32, u32)) -> bool {
        let before = self.center;
        self.center = (self.center.0 + dx, self.center.1 + dy);
        self.clamp(size);
        self.center != before
    }

    /// Zoomed to `zoom`, the point at the area's centre kept there.
    pub fn set_zoom(&mut self, zoom: f64, size: (u32, u32)) {
        let old = self.zoom_of(size);
        let zoom = zoom.clamp(LEVELS[0], LEVELS[LEVELS.len() - 1]);
        if old > 0.0 {
            self.center = (self.center.0 * zoom / old, self.center.1 * zoom / old);
        }
        self.auto = Auto::Off;
        self.zoom = zoom;
        self.clamp(size);
    }

    /// Grey + / Grey -: the next level up or down from the zoom drawn.
    pub fn step(&mut self, up: bool, size: (u32, u32)) {
        if let Some(level) = self.level(up, size) {
            self.set_zoom(level, size);
        }
    }

    /// The next level up or down from the zoom drawn; none past the ends.
    pub fn level(&self, up: bool, size: (u32, u32)) -> Option<f64> {
        let now = self.zoom_of(size);
        if up {
            LEVELS.iter().copied().find(|&level| level > now * 1.0001)
        } else {
            (LEVELS.iter().rev().copied()).find(|&level| level < now / 1.0001)
        }
    }

    /// Grey /: automatic zoom, or 100% from it (PictureView's `OnAutoZoom`).
    pub fn toggle_auto(&mut self, size: (u32, u32)) {
        self.center = (0.0, 0.0);
        if self.auto == Auto::Off {
            self.auto = Auto::Fit;
        } else {
            self.set_zoom(1.0, size);
        }
    }

    /// Grey *: Fit, then Fill, then 100% (PictureView's `OnZoom100`); with Ctrl 100%, Shift Fit, Alt
    /// Fill.
    pub fn cycle(&mut self, size: (u32, u32)) {
        self.center = (0.0, 0.0);
        match self.auto {
            Auto::Off => self.auto = Auto::Fit,
            Auto::Fit => self.auto = Auto::Fill,
            Auto::Fill => self.set_zoom(1.0, size),
        }
    }

    /// The zoom drawn in percent, as the title shows it.
    pub fn percent(&self, size: (u32, u32)) -> u32 {
        (self.zoom_of(size) * 100.0).round() as u32
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
