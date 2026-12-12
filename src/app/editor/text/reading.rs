//! The editor's file as its blocks come (S2d.4b): the view made once the first block tells the code
//! page, the blocks put in the document, the waiting steps done in order, the blocks asked for.

use super::{EditorText, first_break};
use crate::editor::view::edit_view::EditView;
use crate::editor::view::pieces::PieceTable;
use crate::editor::view::{BLOCK, Missing};
use crate::jobs::file_reader::FileReader;

impl EditorText {
    /// The view made once the first block tells the code page.
    pub(super) fn start_view(&mut self) {
        let (Some(len), Some(first)) = (self.len, self.first.as_ref()) else {
            return;
        };
        let (encoding, floor) = crate::app::quick_view_text::told(self.detection, first);
        let from = usize::try_from(floor).unwrap_or(0).min(first.len());
        let eol = first_break(&first[from..], &encoding);
        let mut doc = (self.prepared.take())
            .filter(|doc| doc.size() == len)
            .unwrap_or_else(|| PieceTable::new(len));
        doc.insert_block(0, first.clone());
        // Kept for "Automatic detection" in the code page menu.
        let mut view = EditView::new(doc, (encoding, floor), eol);
        view.set_tab(self.tab);
        view.options = self.options;
        view.set_white(self.white);
        view.locked = self.locked;
        if let Some(marks) = self.kept_marks.take() {
            view.marks = marks;
        }
        if let Some(page) = self.kept_page.take() {
            view.set_encoding(crate::app::quick_view_text::encoding_of_page(page));
        }
        self.view = Some(view);
    }

    /// What the reader brought, the steps it lets through, the blocks the screen asks for; true when
    /// the rows are to be drawn again.
    pub fn pump(&mut self) -> bool {
        let taken = self
            .reader
            .as_ref()
            .map(FileReader::take)
            .unwrap_or_default();
        let mut changed = false;
        if let Some(error) = taken.failed {
            self.failed = Some(error);
            changed = true;
        }
        if self.len.is_none() {
            self.len = taken.len;
        }
        for (index, bytes) in taken.blocks {
            match self.view.as_mut() {
                Some(view) => view.doc_mut().insert_block(index, bytes),
                None if index == 0 => self.first = Some(bytes),
                None => {}
            }
            changed = true;
        }
        if self.view.is_none() {
            match self.len {
                Some(0) => self.first = Some(Vec::new()),
                Some(_) if self.first.is_none() => self.want(0),
                _ => {}
            }
            self.start_view();
            if self.view.is_none() {
                return changed;
            }
            changed = true;
        }
        let stepped = self.step_on();
        let painted = match self.view.as_mut() {
            Some(view) => {
                let changed = view.take_changed();
                let floor = view.window().2;
                self.syntax.tick(view, floor, changed)
            }
            None => false,
        };
        changed | stepped | painted
    }

    /// The waiting steps done in order, the screen kept on the cursor, the counts read.
    fn step_on(&mut self) -> bool {
        let Some(view) = self.view.as_mut() else {
            return false;
        };
        let (width, height) = self.room.get();
        let (width, height) = (usize::from(width).max(1), usize::from(height).max(1));
        let mut changed = false;
        let mut wanted: Option<Missing> = None;
        while let Some(step) = self.waiting.front() {
            match view.apply(step, height) {
                Ok(()) => {
                    self.waiting.pop_front();
                    changed = true;
                }
                Err(missing) => {
                    wanted = Some(missing);
                    break;
                }
            }
        }
        // Not drawn yet: no room to keep the cursor in.
        if wanted.is_none() && self.room.get().0 > 0 {
            wanted = view.scroll(width, height).err();
        }
        if wanted.is_none() {
            wanted = view.screen(width, height).missing;
        }
        if wanted.is_none() {
            match view
                .place()
                .and_then(|place| Ok((place, view.top_number()?)))
            {
                Ok((place, top)) => {
                    changed |= self.place != Some(place) || self.lines.0 != top;
                    self.place = Some(place);
                    self.lines = (top, place.1);
                }
                Err(missing) => wanted = Some(missing),
            }
        }
        if let Some(Missing(index)) = wanted {
            self.want(index);
        }
        changed
    }

    /// Block `index` asked for, and the blocks around it: the moves back over long lines and the
    /// screen after a jump take them next (fewer trips to the reader).
    pub(super) fn want(&self, index: u64) {
        if let Some(reader) = &self.reader {
            reader.want(index);
            for near in [index.checked_sub(1), Some(index + 1), index.checked_sub(2)] {
                if let Some(near) = near.filter(|near| near * BLOCK < self.len.unwrap_or(0)) {
                    reader.want(near);
                }
            }
        }
    }
}
