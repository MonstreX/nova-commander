//! The texts on a panel's bottom frame and its status separator (FAR's `ShowTotalSize`,
//! `ShowSelectedSize`): the totals, the free size, the selection's size.

use ratatui::buffer::Buffer;
use ratatui::style::Style;

use super::Layout;
use crate::app::Panel;
use crate::platform;
use crate::ui::size_format::{SizeStyle, format_size, group_digits};
use crate::ui::theme;
use crate::ui::vmenu::{set_text, to_u16};

/// FAR's `MListFileSize`: "Bytes: 1.21 M, files: 12, folders: 3".
const TOTALS: crate::lang::Msg =
    crate::lang::msg!(ListFileSize, "Bytes: {0}, files: {1}, folders: {2}");

/// FAR's `MListFileSizeStatus`: the totals, then the free size after a stretch of the frame.
const TOTALS_AND_FREE: crate::lang::Msg =
    crate::lang::msg!(ListFileSizeStatus, "{0} ({1}/{2}) {3} {4}");
/// FAR's `MListFreeSize`.
const FREE: crate::lang::Msg = crate::lang::msg!(ListFreeSize, "{0} free bytes");
/// The frame's stretch between the totals and the free size (FAR's three `BS_H2`).
const FRAME_STRETCH: &str = "═══";

/// FAR's `size2str` in its float style: "1.21 M".
fn total_size(bytes: u64) -> String {
    let style = SizeStyle {
        float: true,
        show_unit: true,
        ..SizeStyle::default()
    };
    let size = format_size(bytes, 10, false, style, platform::locale::number_format());
    size.trim().to_string()
}

/// FAR's `ShowTotalSize` on the bottom frame: "Bytes: 1.21 M, files: 12, folders: 3"; with the free
/// size "1.21 M (12/3) ═══ 5.2 G"; the free size alone "5.2 G free bytes" (`?` when the disk does not
/// say). A plugin's panel has a free size with real names (FAR's `OPIF_REALNAMES`) or when its plugin
/// tells one (`OPIF_USEFREESIZE`), and without real names nothing with the totals off.
pub(super) fn draw_totals(buffer: &mut Buffer, layout: &Layout, panel: &Panel) {
    let shows = layout.shows;
    let real_names = panel.has_real_names();
    if !shows.total_info && !real_names {
        return;
    }
    let free = (shows.free_info && (real_names || panel.look.free.is_some()))
        .then(|| panel.free.map_or_else(|| "?".to_string(), total_size));
    let totals = panel.totals();
    let (size, files, folders) = (total_size(totals.bytes), totals.files, totals.folders);
    let text = match (shows.total_info, free) {
        (true, None) => TOTALS.fill(&[&size, &files, &folders]),
        (true, Some(free)) => {
            TOTALS_AND_FREE.fill(&[&size, &files, &folders, &FRAME_STRETCH, &free])
        }
        (false, free) => FREE.fill(&[&free.unwrap_or_else(|| "?".to_string())]),
    };
    let y = layout.bottom();
    let x = draw_centered(buffer, layout, y, &text, theme::total_info());
    // FAR draws the stretch in the frame's colour.
    let room = usize::from(layout.area.width).saturating_sub(4);
    if let Some(at) = text.find(FRAME_STRETCH)
        && text[..at].chars().count() + FRAME_STRETCH.chars().count() <= room
    {
        let before = to_u16(text[..at].chars().count());
        set_text(
            buffer,
            x + 1 + before,
            y,
            FRAME_STRETCH,
            theme::panel_border(),
        );
    }
}

/// The selection size, in bytes with grouped digits, on the status separator (or the bottom frame).
pub(super) fn draw_selected_info(buffer: &mut Buffer, layout: &Layout, panel: &Panel) {
    if panel.selected.is_empty() {
        return;
    }
    let selected = panel.selected_totals();
    // `…` while a marked folder is still being counted (owner: a total that grows).
    let mark = if selected.counting { "…" } else { "" };
    let (bytes, files, folders) = (
        selected.totals.bytes,
        selected.totals.files,
        selected.totals.folders,
    );
    let numbers = platform::locale::number_format();
    let available = usize::from(layout.area.width).saturating_sub(4);
    let message = |size: String| TOTALS.fill(&[&format!("{size}{mark}"), &files, &folders]);
    let mut text = message(group_digits(bytes, numbers.thousands_separator));
    if text.chars().count() > available {
        let plain = bytes.to_string();
        let size = if plain.len() <= 6 {
            plain
        } else {
            let style = SizeStyle {
                show_unit: true,
                ..SizeStyle::default()
            };
            format_size(bytes, 6, false, style, numbers)
                .trim()
                .to_string()
        };
        text = message(size).chars().take(available).collect();
    }
    // FAR's `m_Where.bottom - 2 * ShowPanelStatus`: the bottom frame without the status line.
    let y = layout.bottom() - 2 * u16::from(layout.shows.status_line);
    draw_centered(buffer, layout, y, &text, theme::selected_info());
}

/// `text` centred between spaces on the row `y`; returns where the first space is.
fn draw_centered(buffer: &mut Buffer, layout: &Layout, y: u16, text: &str, style: Style) -> u16 {
    let available = usize::from(layout.area.width).saturating_sub(4);
    let text: String = text.chars().take(available).collect();
    let length = text.chars().count();
    let x = layout.area.x + 1 + to_u16((available - length) / 2);
    set_text(buffer, x, y, &format!(" {text} "), style);
    x
}
