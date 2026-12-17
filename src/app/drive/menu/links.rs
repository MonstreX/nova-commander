//! The user's own links in the menu of Alt+F1 / Alt+F2 (U13b; the idea is the FAR plugin DiskMenu's, by
//! Artem Senichev: its behaviour, not its code), under the drives (the places, the bookmarks) and a
//! "Links" separator: a folder with variables, a special folder wherever the system keeps it, a plugin's
//! command, on Windows a path read from the registry, a submenu of more links.
//! - Enter or the hotkey: the menu's panel goes there (a folder that is not there: the nearest one that
//!   is, asked first), the plugin runs the command for that panel, the submenu opens in the menu's place
//!   (Right too; Esc, BS or Left comes back); Shift+Enter: the folder opened by the system;
//! - Ctrl+L on any line: a new link (FAR's Ins on a drive closes its tray, far2l's opens the bookmarks);
//!   on a link Ins too, F4 / Ctrl+A changes it, Del deletes it, Ctrl+Up and Ctrl+Down move it
//!   (`drive::menu::link_form`).
//!
//! They are kept as `driveMenu.links`; one without a key of the user's gets a free one as the plugins'
//! items do.

use std::io;
use std::path::{Path, PathBuf};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::link_form::{LinkKind, special_name};
use super::{Bookmark, CHANGE_DRIVE, DriveMenu};
use crate::app::dialog::{ConfirmAction, Dialog};
use crate::app::drive::actions::MenuPlace;
use crate::app::{App, Overlay, Side};
use crate::lang::{Msg, msg};
use crate::settings::DriveLink;
use crate::terminal::Environment;
use crate::vfs::VfsPath;

const LINKS_TITLE: Msg = msg!(DriveLinks, "Links");
/// The special folder the system knows nothing of: the other panel's.
pub(super) const OTHER_PANEL: &str = "otherPanel";

/// The links' lines of the menu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Links {
    pub lines: Vec<LinkLine>,
    /// The name of the submenu they are, shown alone; none under the drives.
    pub submenu: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkLine {
    /// The link's place among its submenu's; none: a line across the menu with its label in it.
    pub link: Option<usize>,
    pub label: String,
    pub hotkey: Option<char>,
    pub submenu: bool,
}

impl LinkLine {
    fn across(title: &str) -> Self {
        Self {
            link: None,
            label: title.to_string(),
            hotkey: None,
            submenu: false,
        }
    }
}

impl Links {
    /// The lines of `links`: under the drives after their title (none: nothing), or a submenu's, an empty
    /// one saying how a link comes into it.
    fn of(links: &[DriveLink], submenu: Option<String>) -> Self {
        let mut lines = Vec::new();
        match (submenu.is_some(), links.is_empty()) {
            (false, false) => lines.push(LinkLine::across(LINKS_TITLE.text())),
            (true, true) => {
                let empty = msg!(DriveLinksEmpty, "No links yet: Ins adds one");
                lines.push(LinkLine::across(empty.text()));
            }
            _ => {}
        }
        for (at, link) in links.iter().enumerate() {
            if link.separator && at > 0 {
                lines.push(LinkLine::across(""));
            }
            lines.push(LinkLine {
                link: Some(at),
                label: label(link),
                hotkey: link.hotkey.chars().next().filter(|key| *key != ' '),
                submenu: LinkKind::of(link) == LinkKind::Menu,
            });
        }
        Self { lines, submenu }
    }

    /// The keys the user gave them.
    pub(super) fn keys(&self) -> impl Iterator<Item = char> {
        self.lines.iter().filter_map(|line| line.hotkey)
    }

    /// Free keys for the links without the user's, none of `taken`.
    fn give_free_keys(&mut self, taken: impl Iterator<Item = char>) {
        let mut taken: Vec<char> = (taken.chain(self.keys()))
            .map(|key| key.to_ascii_uppercase())
            .collect();
        let without =
            (self.lines.iter_mut()).filter(|line| line.link.is_some() && line.hotkey.is_none());
        for line in without {
            let Some(key) = super::plugins::free_key(&taken) else {
                return;
            };
            line.hotkey = Some(key);
            taken.push(key);
        }
    }
}

/// A link as the menu names it: its name, else what it goes to.
pub(super) fn label(link: &DriveLink) -> String {
    match LinkKind::of(link) {
        _ if !link.name.is_empty() => link.name.clone(),
        LinkKind::Special => special_name(&link.target),
        LinkKind::Menu => msg!(DriveLinkSubmenu, "Submenu").to_string(),
        _ => link.target.clone(),
    }
}

impl DriveMenu {
    /// The line the links start at (their title's under the drives).
    pub fn links_start(&self) -> usize {
        let bookmarks = self.bookmarks.len();
        self.drives.len() + if bookmarks == 0 { 0 } else { bookmarks + 1 }
    }

    fn link_line(&self, line: usize) -> Option<&LinkLine> {
        self.links.lines.get(line.checked_sub(self.links_start())?)
    }

    /// The link on line `line`, by its place among its submenu's.
    pub fn link_at(&self, line: usize) -> Option<usize> {
        self.link_line(line)?.link
    }

    /// Whether line `line` is a submenu of links.
    pub fn is_submenu(&self, line: usize) -> bool {
        self.link_line(line).is_some_and(|line| line.submenu)
    }

    fn line_of_link(&self, at: usize) -> Option<usize> {
        let line = (self.links.lines.iter()).position(|line| line.link == Some(at))?;
        Some(self.links_start() + line)
    }

    /// The first link with the hotkey `key`, in either case.
    pub(super) fn link_of_key(&self, key: char) -> Option<usize> {
        let same = |hotkey: char| hotkey.to_lowercase().eq(key.to_lowercase());
        (self.links.lines.iter())
            .find(|line| line.hotkey.is_some_and(same))
            .and_then(|line| line.link)
    }

    /// The keys of the links without the user's: none another line of the menu has.
    pub(super) fn give_links_keys(&mut self) {
        let drives = self.drives.iter().filter_map(|drive| {
            let place = drive.location.as_ref().and_then(|place| place.hotkey);
            drive.letter.or(place)
        });
        let bookmarks = self.bookmarks.iter().filter_map(Bookmark::hotkey);
        let plugins = self.plugins.iter().filter_map(|item| item.hotkey);
        self.links
            .give_free_keys(drives.chain(bookmarks).chain(plugins));
    }

    /// The cursor on the link `at`, when there is such a line.
    pub(super) fn select_link(&mut self, at: Option<usize>) {
        if let Some(line) = at.and_then(|at| self.line_of_link(at)) {
            self.selected = line;
        }
    }
}

/// The question about a link: to delete it, or to go to the nearest folder there is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkQuestion {
    Delete(usize),
    GoTo(PathBuf),
}

/// The links of the submenu `path` of `links`, each number a submenu's place in the one above.
fn level<'a>(links: &'a [DriveLink], path: &[usize]) -> Option<&'a [DriveLink]> {
    match path.split_first() {
        None => Some(links),
        Some((at, rest)) => level(&links.get(*at)?.links, rest),
    }
}

fn level_mut<'a>(links: &'a mut Vec<DriveLink>, path: &[usize]) -> Option<&'a mut Vec<DriveLink>> {
    match path.split_first() {
        None => Some(links),
        Some((at, rest)) => level_mut(&mut links.get_mut(*at)?.links, rest),
    }
}

impl App {
    /// The links of the submenu open, or those under the drives.
    pub(super) fn links(&self) -> &[DriveLink] {
        let links = &self.config.location_menu.links;
        level(links, &self.remembered.links_path).unwrap_or_default()
    }

    /// The same to change; the cursor is to be on the link `cursor` when the menu is back.
    pub(super) fn change_links(&mut self, cursor: usize) -> Option<&mut Vec<DriveLink>> {
        self.remembered.link_chosen = Some(cursor);
        level_mut(
            &mut self.config.location_menu.links,
            &self.remembered.links_path,
        )
    }

    /// The lines of the submenu open, or of the links under the drives.
    pub(super) fn links_shown(&self) -> Links {
        let name = self
            .remembered
            .links_path
            .split_last()
            .and_then(|(at, path)| {
                let above = level(&self.config.location_menu.links, path)?;
                above.get(*at).map(label)
            });
        Links::of(self.links(), name)
    }

    /// The submenu open in the drives' place, line `selected` under the cursor; false with none open.
    pub(super) fn show_links_submenu(&mut self, side: Side, selected: usize) -> bool {
        let links = self.links_shown();
        if links.submenu.is_none() {
            self.remembered.links_path.clear();
            return false;
        }
        let mut menu = DriveMenu {
            side,
            drives: Vec::new(),
            bookmarks: Vec::new(),
            links,
            plugins: Vec::new(),
            selected,
            columns: self.config.drive_columns,
            top: std::cell::Cell::new(0),
        };
        menu.give_links_keys();
        menu.selected = menu.fit(selected);
        menu.select_link(self.remembered.link_chosen.take());
        self.overlay = Some(Overlay::DriveMenu(menu));
        true
    }

    /// The links' keys: a new one anywhere, a submenu left, the link under the cursor's; false for others.
    pub(super) fn link_key(&mut self, menu: &DriveMenu, key: KeyEvent) -> bool {
        let place = MenuPlace {
            side: menu.side,
            selected: menu.selected,
        };
        let link = menu.link_at(menu.selected);
        let in_submenu = menu.links.submenu.is_some();
        let plain = key.modifiers.is_empty();
        match key.code {
            KeyCode::Char(ch)
                if key.modifiers == KeyModifiers::CONTROL
                    && super::latin_letter(ch) == Some('L') =>
            {
                self.ask_new_link(place, link);
            }
            KeyCode::Insert if plain && (in_submenu || link.is_some()) => {
                self.ask_new_link(place, link);
            }
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Left if plain && in_submenu => {
                self.remembered.link_chosen = self.remembered.links_path.pop();
                self.back_to_drive_menu(place);
            }
            // An empty submenu has nothing to choose: it stays.
            KeyCode::Enter if in_submenu && link.is_none() => {
                self.overlay = Some(Overlay::DriveMenu(menu.clone()));
            }
            _ => return link.is_some_and(|at| self.key_on_link(menu, at, key)),
        }
        true
    }

    fn key_on_link(&mut self, menu: &DriveMenu, at: usize, key: KeyEvent) -> bool {
        let place = MenuPlace {
            side: menu.side,
            selected: menu.selected,
        };
        let held = key.modifiers;
        let (plain, ctrl) = (held.is_empty(), held == KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Enter if plain => self.open_link(at, menu.side),
            KeyCode::Right if plain && menu.is_submenu(menu.selected) => {
                self.open_link(at, menu.side);
            }
            KeyCode::Enter if held == KeyModifiers::SHIFT => {
                // The menu stays, as on a drive.
                self.overlay = Some(Overlay::DriveMenu(menu.clone()));
                self.go_to_link(at, menu.side, true);
            }
            KeyCode::F(4) if plain => self.ask_change_link(place, at),
            KeyCode::Char('a' | 'A') if ctrl => self.ask_change_link(place, at),
            KeyCode::Delete if plain => self.ask_delete_link(place, at),
            KeyCode::Up | KeyCode::Down if ctrl => {
                self.move_link(menu.clone(), at, key.code == KeyCode::Down);
            }
            _ => return false,
        }
        true
    }

    /// Ctrl+Up, Ctrl+Down: the link changes places with the one next to it, the cursor on it.
    fn move_link(&mut self, mut menu: DriveMenu, at: usize, down: bool) {
        let other = if down {
            Some(at + 1)
        } else {
            at.checked_sub(1)
        };
        if let Some(other) = other.filter(|other| *other < self.links().len())
            && let Some(links) = self.change_links(other)
        {
            links.swap(at, other);
            menu.links = self.links_shown();
            menu.give_links_keys();
            menu.select_link(self.remembered.link_chosen.take());
        }
        self.overlay = Some(Overlay::DriveMenu(menu));
    }

    /// Enter or the hotkey.
    pub(super) fn open_link(&mut self, at: usize, side: Side) {
        let Some(link) = self.links().get(at) else {
            return;
        };
        match LinkKind::of(link) {
            LinkKind::Menu => {
                self.remembered.links_path.push(at);
                self.show_links_submenu(side, 0);
            }
            LinkKind::Command => {
                let line = self.terminal.environment.expand(&link.target);
                if !self.plugin_command_for(&line, side) {
                    let refused = msg!(DriveLinkNoPlugin, "No plugin takes the command {0}");
                    self.show_dialog(Dialog::error(
                        CHANGE_DRIVE.text(),
                        vec![refused.fill(&[&line])],
                    ));
                }
            }
            LinkKind::Folder | LinkKind::Special | LinkKind::Registry => {
                self.go_to_link(at, side, false);
            }
        }
    }

    /// The panel of `side` to the link's folder, or (`outside`) the folder opened by the system; looked
    /// for beside the UI (a share that does not answer, the registry).
    fn go_to_link(&mut self, at: usize, side: Side, outside: bool) {
        let Some(link) = self.links().get(at) else {
            return;
        };
        let target = link.target.trim();
        let place = match LinkKind::of(link) {
            LinkKind::Special if target == OTHER_PANEL => {
                let Some(folder) = self.other_folder(side) else {
                    return;
                };
                LinkPlace::Folder(folder)
            }
            LinkKind::Special => LinkPlace::Special(target.to_string()),
            LinkKind::Registry => {
                let environment = Box::new(self.terminal.environment.clone());
                LinkPlace::Registry(target.to_string(), environment)
            }
            LinkKind::Command | LinkKind::Menu => return,
            LinkKind::Folder => {
                let path = VfsPath::parse(&self.terminal.environment.expand(target));
                match path.as_local() {
                    Some(folder) => LinkPlace::Folder(folder.to_path_buf()),
                    // A provider's path (`sftp://...`): its plugin says what is there.
                    None if outside => return,
                    None => return self.enter_drive_folder(side, &path, CHANGE_DRIVE.text()),
                }
            }
        };
        self.wait_for(Vec::new(), move || {
            let found = place.find();
            Box::new(move |app: &mut App| app.link_found(found, side, outside))
        });
        self.label_waiting(msg!(UserLookingForTheFolder, "Looking for the folder…").text());
    }

    fn link_found(&mut self, found: io::Result<Found>, side: Side, outside: bool) {
        match found {
            Ok(Found::There(folder)) if outside => {
                self.open_by_system(folder, CHANGE_DRIVE.text());
            }
            Ok(Found::There(folder)) => {
                let folder = VfsPath::local(folder);
                self.enter_drive_folder(side, &folder, CHANGE_DRIVE.text());
            }
            Ok(Found::Nearest { asked, nearest }) if !outside => {
                self.ask_nearest(&asked, nearest, side);
            }
            Ok(Found::Nearest { asked, .. }) => {
                let lines = vec![NOT_AVAILABLE.to_string(), asked.display().to_string()];
                self.show_dialog(Dialog::error(CHANGE_DRIVE.text(), lines));
            }
            Err(error) => self.show_error(CHANGE_DRIVE.text(), &error),
        }
    }

    /// DiskMenu's question: the folder is not there, the nearest one above it that is.
    fn ask_nearest(&mut self, asked: &Path, nearest: PathBuf, side: Side) {
        let lines = vec![
            NOT_AVAILABLE.to_string(),
            asked.display().to_string(),
            msg!(DriveLinkNearest, "Go to the nearest one that is?").to_string(),
            nearest.display().to_string(),
        ];
        self.ask_about_link(lines, LinkQuestion::GoTo(nearest), side, 0);
    }

    fn ask_delete_link(&mut self, place: MenuPlace, at: usize) {
        let Some(link) = self.links().get(at) else {
            return;
        };
        let question = if link.links.is_empty() {
            msg!(DriveLinkDelete, "Do you want to delete the link")
        } else {
            msg!(
                DriveLinkDeleteSubmenu,
                "Do you want to delete the submenu with all its links"
            )
        };
        let lines = vec![question.to_string(), label(link)];
        self.ask_about_link(lines, LinkQuestion::Delete(at), place.side, place.selected);
    }

    fn ask_about_link(
        &mut self,
        lines: Vec<String>,
        question: LinkQuestion,
        side: Side,
        selected: usize,
    ) {
        self.show_dialog(Dialog::Confirm {
            title: LINKS_TITLE.to_string(),
            lines,
            buttons: vec![msg!(Yes, "Yes").text(), msg!(No, "No").text()],
            focused: 0,
            danger: true,
            action: ConfirmAction::DriveLink(question, MenuPlace { side, selected }),
        });
    }

    /// Yes does it; No brings the menu back.
    pub(in crate::app) fn answer_link_question(
        &mut self,
        question: LinkQuestion,
        place: MenuPlace,
        yes: bool,
    ) {
        match question {
            LinkQuestion::GoTo(folder) if yes => {
                let folder = VfsPath::local(folder);
                return self.enter_drive_folder(place.side, &folder, CHANGE_DRIVE.text());
            }
            LinkQuestion::Delete(at) if yes => {
                if let Some(links) = self.change_links(at.saturating_sub(1)) {
                    links.remove(at);
                }
                // The next link comes under the cursor; the last one gone: the one above it.
                if at < self.links().len() {
                    self.remembered.link_chosen = Some(at);
                }
            }
            _ => {}
        }
        self.back_to_drive_menu(place);
    }
}

const NOT_AVAILABLE: Msg = msg!(DriveLinkNotThere, "The folder is not available:");

/// Where a link goes, to be looked for on a worker.
enum LinkPlace {
    Folder(PathBuf),
    Special(String),
    /// The registry's value, its text's variables replaced with these.
    Registry(String, Box<Environment>),
}

/// What is there.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    There(PathBuf),
    /// Not there: the nearest folder above it that is.
    Nearest {
        asked: PathBuf,
        nearest: PathBuf,
    },
}

impl LinkPlace {
    fn find(self) -> io::Result<Found> {
        let unknown = |text: String| io::Error::new(io::ErrorKind::NotFound, text);
        let folder = match self {
            Self::Folder(folder) => folder,
            Self::Special(name) => {
                crate::platform::places::special_folder(&name).ok_or_else(|| {
                    let text = msg!(DriveLinkNoSpecial, "This system has no folder \"{0}\"");
                    unknown(text.fill(&[&special_name(&name)]))
                })?
            }
            Self::Registry(place, environment) => {
                let text = crate::platform::places::registry_text(&place).ok_or_else(|| {
                    let text = msg!(DriveLinkNoValue, "The registry has no path at {0}");
                    unknown(text.fill(&[&place]))
                })?;
                PathBuf::from(environment.expand(text.trim().trim_matches('"')))
            }
        };
        nearest_folder(folder)
    }
}

/// `asked` when it is a folder, the folder of a file; else the nearest one above.
fn nearest_folder(asked: PathBuf) -> io::Result<Found> {
    let error = match std::fs::metadata(&asked) {
        Ok(there) if there.is_dir() => return Ok(Found::There(asked)),
        Ok(_) => None,
        Err(error) => Some(error),
    };
    let nearest = (asked.ancestors().skip(1))
        .find(|folder| folder.is_dir())
        .map(Path::to_path_buf);
    match (nearest, error) {
        (Some(folder), None) => Ok(Found::There(folder)),
        (Some(nearest), Some(_)) => Ok(Found::Nearest { asked, nearest }),
        (None, Some(error)) => Err(error),
        (None, None) => Err(io::ErrorKind::NotADirectory.into()),
    }
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
