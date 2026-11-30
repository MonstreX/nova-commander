//! A placed dialog fitted to its labels in the language shown (ADR-0033 L3): a port of a FAR dialog
//! built by FAR's `DialogBuilder` (sized to its texts) keeps the English sizes it was laid out with,
//! so a longer language's label would pass the frame. [`Dialog::fit_texts`] widens it as the builder
//! would, the items reaching its right side (boxes, lines) stretched with it. Only the right side is
//! measured: items side by side on a row (two columns of boxes, buttons at their own columns) are the
//! port's to place by [`shown_width`].

use super::{Dialog, DialogItem, ItemKind};

/// The columns between an item's end and the dialog's right edge: one blank, the frame, its margin
/// (the frame of a dialog `width` wide stands at `width - 4`).
const RIGHT: i64 = 5;
/// A row centred in the dialog leaves its frame and a margin on each side.
const SIDES: i64 = 10;

impl Dialog {
    /// Wider when a label would pass its right frame (FAR's `DialogBuilder` sizing a dialog to its
    /// texts): the items whose right end is at the dialog's right side (boxes, edit lines) stretched by
    /// as much. A dialog without a [`Dialog::size`] is laid out by the program and needs none.
    #[must_use]
    pub fn fit_texts(mut self) -> Self {
        let Some((width, height)) = self.size else {
            return self;
        };
        let old = i64::from(width);
        let shown = || self.items.iter().filter(|item| !item.hidden);
        let mut needed = shown().map(right_end).max().unwrap_or(0) + RIGHT;
        // The buttons centred together (FAR's `DIF_CENTERGROUP`): a row of them, a blank between.
        let mut rows: Vec<(i32, i64)> = Vec::new();
        for item in shown().filter(|item| item.kind == ItemKind::Button && item.center_group) {
            let row = item.place.1;
            let wide = label_width(item) + 4;
            match rows.iter_mut().find(|(y, _)| *y == row) {
                Some((_, total)) => *total += wide + 1,
                None => rows.push((row, wide)),
            }
        }
        needed = needed.max(
            rows.iter()
                .map(|(_, total)| total + SIDES)
                .max()
                .unwrap_or(0),
        );
        if needed <= old {
            return self;
        }
        let grow = i32::try_from(needed - old).unwrap_or(0);
        for item in &mut self.items {
            let (x1, _, x2, _) = item.place;
            if x2 > x1 && i64::from(x2) >= old - RIGHT - 1 {
                item.place.2 = x2.saturating_add(grow);
            }
        }
        self.size = Some((u32::try_from(needed).unwrap_or(width), height));
        self
    }
}

impl DialogItem {
    /// FAR's OK / Cancel row of a placed dialog (`DIF_CENTERGROUP`, `DialogBuilder`'s
    /// `AddOKCancel`): the first the default button, both centred together on row `y`.
    pub fn ok_cancel(ok: &str, cancel: &str, y: i32) -> [Self; 2] {
        [
            Self::button(ok)
                .default_button()
                .at(0, y, 0, y)
                .center_group(),
            Self::button(cancel).at(0, y, 0, y).center_group(),
        ]
    }
}

/// The columns a label takes as shown: its `&` hotkey mark left out, `&&` one `&` (FAR's `HiStrlen`),
/// for a port placing an item after a label of the language shown.
pub fn shown_width(label: &str) -> i32 {
    let mut count = 0usize;
    let mut chars = label.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '&' || chars.next_if_eq(&'&').is_some() {
            count += 1;
        }
    }
    i32::try_from(count).unwrap_or(i32::MAX / 4)
}

fn label_width(item: &DialogItem) -> i64 {
    i64::from(shown_width(&item.text))
}

/// The column after the item's label (0 for one with none or laid out by its own coordinates).
fn right_end(item: &DialogItem) -> i64 {
    let x1 = i64::from(item.place.0);
    let label = label_width(item);
    match item.kind {
        // Centred: its frame and margins on each side.
        ItemKind::Text | ItemKind::Separator if x1 < 0 => label + SIDES - RIGHT,
        ItemKind::Text => x1 + label,
        ItemKind::Check | ItemKind::Radio => x1 + 4 + label,
        ItemKind::Button if !item.center_group => x1 + label + 4,
        // A title in a frame or a line: `═ Title ═`.
        ItemKind::Box | ItemKind::Separator if label > 0 => x1 + label + 4,
        _ => 0,
    }
}

#[cfg(test)]
#[path = "dialog_fit_tests.rs"]
mod tests;
