//! far2l's bookmarks in its location menu (`panel.cpp` `AddBookmarkItems`, its `SHORTCUT` items): far2l's
//! bookmarks are FAR's folder shortcuts, here the ten lists of RCtrl+0..9, each one with a folder a line
//! after the places and a "Bookmarks" separator, `&n  ` and the list's first folder (far2l's
//! `TruncPathStr(.., 64)`). Ctrl+8 shows or hides them, Ctrl+6 the mounts (`locationMenu.*`).
//! - Enter or the digit on a bookmark: the menu's panel goes there (`ExecShortcutFolder`; a list of
//!   several is shown to choose from, as RCtrl and its digit do);
//! - Del: a list of one cleared (`Bookmarks::Clear`), one of several opened to change, as the
//!   shortcuts' Del does; F4 / Ctrl+A: the shortcuts at its list (`ShowBookmarksMenu(n)`);
//! - Ins / Ctrl+N on any line: the shortcuts (`ShowBookmarksMenu()`).
//!
//! The menu comes back after a change, and when the shortcuts opened from it close with Esc (far2l's
//! `return SelPos`); a folder chosen in them leaves it closed (far2l opens it once more).

#[path = "location_options.rs"]
mod location_options;

use crate::lang::{Msg, msg};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::DriveMenu;
use crate::app::drive_actions::MenuPlace;
use crate::app::shortcuts::{Target, is_service};
use crate::app::{App, Overlay};
use crate::vfs::local::Drive;

/// far2l's `TruncPathStr(ShortcutPath, 64)`.
const PATH_WIDTH: usize = 64;

/// The separator's title over the bookmarks (far2l's `BookmarksTitle`).
pub const BOOKMARKS_TITLE: Msg = msg!(DriveBookmarks, "Bookmarks");

/// A bookmark of the location menu: a list of folder shortcuts with a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    /// The list of RCtrl and this digit.
    pub list: usize,
    /// The list's first folder, its variables replaced, cut to far2l's 64 cells.
    pub folder: String,
}

impl Bookmark {
    /// Its hot key: the list's digit.
    pub fn hotkey(&self) -> Option<char> {
        char::from_digit(u32::try_from(self.list).ok()?, 10)
    }
}

impl DriveMenu {
    /// far2l's location menu, not FAR's drives.
    pub fn is_locations(&self) -> bool {
        self.drives
            .first()
            .is_some_and(|drive| drive.location.is_some())
    }

    /// The bookmark on line `line`: after the places and the separator.
    pub fn bookmark_at(&self, line: usize) -> Option<&Bookmark> {
        self.bookmarks.get(line.checked_sub(self.drives.len() + 1)?)
    }

    /// The line of the plugins' separator: after the places, and the bookmarks with theirs.
    pub fn plugins_separator(&self) -> usize {
        let bookmarks = self.bookmarks.len();
        self.drives.len() + if bookmarks == 0 { 0 } else { bookmarks + 1 }
    }

    /// The bookmark of digit `key`, unless a place has that hot key (the places' lines come first, as
    /// far2l's menu finds the first line with the key).
    fn bookmark_of_key(&self, key: char) -> Option<&Bookmark> {
        if crate::app::drive_locations::by_hotkey(&self.drives, key).is_some() {
            return None;
        }
        (self.bookmarks.iter()).find(|bookmark| bookmark.hotkey() == Some(key))
    }
}

impl App {
    /// The bookmarks of a menu over `drives`: none in FAR's drive menu or when Ctrl+8 hid them.
    pub(in crate::app) fn location_bookmarks(&self, drives: &[Drive]) -> Vec<Bookmark> {
        let locations = drives.first().is_some_and(|drive| drive.location.is_some());
        if !locations || !self.config.location_menu.show_bookmarks {
            return Vec::new();
        }
        (self.shortcuts.lists.iter().enumerate())
            .filter_map(|(list, shortcuts)| {
                let first = shortcuts.iter().find(|shortcut| !is_service(shortcut))?;
                let folder = self.environment.expand(&first.folder);
                Some(Bookmark {
                    list,
                    folder: crate::app::text_cut::truncate_path(&folder, PATH_WIDTH),
                })
            })
            .collect()
    }

    /// far2l's keys of the location menu as a whole and of its bookmarks; false for other keys and in
    /// FAR's drive menu.
    pub(in crate::app) fn location_menu_key(&mut self, menu: &DriveMenu, key: KeyEvent) -> bool {
        if !menu.is_locations() {
            return false;
        }
        let place = MenuPlace {
            side: menu.side,
            selected: menu.selected,
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let shown = &mut self.config.location_menu;
        match key.code {
            KeyCode::Char('6') if ctrl => shown.show_mounts = !shown.show_mounts,
            KeyCode::Char('8') if ctrl => shown.show_bookmarks = !shown.show_bookmarks,
            // far2l's `KEY_F9` alone: Shift+F9 and Alt+Shift+F9 are the plugins' (R1v D3).
            KeyCode::F(9) if key.modifiers == KeyModifiers::NONE => {
                self.ask_location_options(place);
                return true;
            }
            KeyCode::Insert | KeyCode::Char('n' | 'N') if key.code == KeyCode::Insert || ctrl => {
                self.open_bookmarks(place, 0);
                return true;
            }
            KeyCode::Char(ch) if !ctrl && !alt => {
                let digit = super::latin_key(ch);
                let Some(bookmark) = menu.bookmark_of_key(digit) else {
                    return false;
                };
                self.use_shortcut(bookmark.list, Target::Panel(menu.side));
                return true;
            }
            _ => {
                return (menu.bookmark_at(menu.selected).cloned())
                    .is_some_and(|bookmark| self.bookmark_key(&bookmark, key, place));
            }
        }
        self.reopen_drive_menu(place.side, place.selected);
        true
    }

    /// Enter, Del, F4 and Ctrl+A on the bookmark selected; false for other keys.
    fn bookmark_key(&mut self, bookmark: &Bookmark, key: KeyEvent, place: MenuPlace) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Enter if key.modifiers.is_empty() => {
                self.use_shortcut(bookmark.list, Target::Panel(place.side));
            }
            KeyCode::Delete => self.clear_bookmark(bookmark.list, place),
            KeyCode::F(4) => self.open_bookmarks(place, bookmark.list),
            KeyCode::Char('a' | 'A') if ctrl => self.open_bookmarks(place, bookmark.list),
            _ => return false,
        }
        true
    }

    /// Del: a list of one cleared and the menu back; one of several (or with its title) opened to
    /// change from the shortcuts, as their Del does.
    fn clear_bookmark(&mut self, list: usize, place: MenuPlace) {
        let shortcuts = &mut self.shortcuts.lists[list];
        if shortcuts.len() <= 1 {
            shortcuts.clear();
            return self.reopen_drive_menu(place.side, place.selected);
        }
        self.open_bookmarks(place, list);
        if let Some(Overlay::Shortcuts(menu)) = self.overlay.take() {
            let delete = KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE);
            self.handle_shortcut_menu_key(menu, delete);
        }
    }

    /// Commands > Folder shortcuts at `list`, the location menu back when it closes.
    fn open_bookmarks(&mut self, place: MenuPlace, list: usize) {
        self.open_folder_shortcuts();
        if let Some(Overlay::Shortcuts(menu)) = &mut self.overlay {
            menu.selected = list;
        }
        self.shortcuts.drive_menu = Some(place);
    }

    /// The shortcuts opened from the location menu closed with Esc: the menu comes back.
    pub(in crate::app) fn back_to_location_menu(&mut self) {
        if let Some(place) = self.shortcuts.drive_menu.take() {
            self.back_to_drive_menu(place);
        }
    }
}

#[cfg(test)]
#[path = "drive_menu_bookmarks_tests.rs"]
mod tests;
