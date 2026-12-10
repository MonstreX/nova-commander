//! A window's picture in the terminal's real pixels (API 18, ADR-0038 §7): what a frame may show in
//! pixels and the picture put over its cells.

use crate::api;

/// A protocol a terminal draws real pixels by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Sixel,
    Kitty,
    /// API 19: a window of the program's own over the classic console's cells.
    Window,
    /// API 21 (U10d): a window of the program's own over the whole monitor, the picture of the
    /// monitor's pixels ([`Graphics::screen`]) over all the frame's cells; never one found.
    Screen,
}

impl Protocol {
    pub(crate) fn code(protocol: Option<Self>) -> u32 {
        match protocol {
            None => api::GRAPHICS_NONE,
            Some(Self::Sixel) => api::GRAPHICS_SIXEL,
            Some(Self::Kitty) => api::GRAPHICS_KITTY,
            Some(Self::Window) => api::GRAPHICS_WINDOW,
            Some(Self::Screen) => api::GRAPHICS_SCREEN,
        }
    }

    pub(crate) fn of(code: u32) -> Option<Self> {
        match code {
            api::GRAPHICS_SIXEL => Some(Self::Sixel),
            api::GRAPHICS_KITTY => Some(Self::Kitty),
            api::GRAPHICS_WINDOW => Some(Self::Window),
            _ => None,
        }
    }
}

/// What a window's frame may show in pixels: a cell's size in pixels and the protocol the program found
/// the terminal draws them by (none: the cells only, unless the plugin names one; a cell of none when
/// the terminal draws no pixels but the monitor may show them); the monitor's pixels a
/// [`Protocol::Screen`] picture covers, none where the program shows none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Graphics {
    pub cell: (u32, u32),
    pub found: Option<Protocol>,
    pub screen: Option<(u32, u32)>,
}

/// A picture in real pixels over a frame's cells: `pixels` RGBA of `size`, over `cells` from `at`;
/// `key` the same while the pixels are; `protocol` none: the one the program found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub at: (u16, u16),
    pub cells: (u16, u16),
    pub size: (u32, u32),
    pub pixels: Vec<u8>,
    pub key: u64,
    pub protocol: Option<Protocol>,
}
