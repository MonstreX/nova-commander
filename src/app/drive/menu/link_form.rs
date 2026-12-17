//! The dialog of a link of the drive menu (`drive::menu::links`): its name and hotkey, what it goes to
//! and where, a line above it. What cannot be anywhere (an empty line, a command without its plugin's
//! prefix) is refused, the dialog back as it was; a folder that is not there is kept - it may be on a
//! disk put in later - and asked about when it is gone to.

use super::links::OTHER_PANEL;
use crate::app::App;
use crate::app::dialog::{ConfirmAction, Dialog, FormAction};
use crate::app::drive::actions::MenuPlace;
use crate::app::form::{Control, EditHistory, Form, Item, ListLine};
use crate::app::line_input::LineInput;
use crate::app::masked_input::MaskedInput;
use crate::lang::{Msg, msg};
use crate::platform::places::{READS_REGISTRY, SPECIAL_FOLDERS};
use crate::settings::DriveLink;

const NAME: usize = 1;
const KEY: usize = 3;
const KIND: usize = 5;
const SPECIAL: usize = 7;
const TARGET_LABEL: usize = 8;
const TARGET: usize = 9;
const SEPARATOR: usize = 10;
const OK: usize = 12;

const WIDTH: u16 = 72;
/// The second column's items.
const SECOND: u16 = 38;

/// What a link goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    Folder,
    Special,
    Command,
    Registry,
    Menu,
}

/// The kinds as the settings keep them and the dialog names them.
const KINDS: [(LinkKind, &str, Msg); 5] = [
    (LinkKind::Folder, "folder", msg!(DriveLinkFolder, "Folder")),
    (
        LinkKind::Special,
        "special",
        msg!(DriveLinkSpecial, "Special folder"),
    ),
    (
        LinkKind::Command,
        "command",
        msg!(DriveLinkCommand, "Plugin's command"),
    ),
    (
        LinkKind::Registry,
        "registry",
        msg!(DriveLinkRegistry, "Path from the registry"),
    ),
    (LinkKind::Menu, "menu", msg!(DriveLinkSubmenu, "Submenu")),
];

impl LinkKind {
    /// The link's kind; one this version does not know is a folder's.
    pub fn of(link: &DriveLink) -> Self {
        (KINDS.iter())
            .find(|(_, id, _)| *id == link.kind)
            .map_or(Self::Folder, |(kind, ..)| *kind)
    }

    fn id(self) -> &'static str {
        (KINDS.iter())
            .find(|(kind, ..)| *kind == self)
            .map_or("folder", |(_, id, _)| id)
    }

    /// The target's line is the one to write it in (a special folder is chosen, a submenu has none).
    fn is_written(self) -> bool {
        matches!(self, Self::Folder | Self::Command | Self::Registry)
    }

    /// The target's label, saying how it is written.
    fn target_label(self) -> Msg {
        match self {
            Self::Command => msg!(DriveLinkCommandLabel, "Co&mmand (prefix:text):"),
            Self::Registry => msg!(
                DriveLinkRegistryLabel,
                "Registry &value (HKCU\\Key\\Value):"
            ),
            _ => msg!(DriveLinkFolderLabel, "&Path (variables may be used):"),
        }
    }
}

/// The special folders' names.
const SPECIAL_NAMES: [(&str, Msg); 29] = [
    (OTHER_PANEL, msg!(PlaceOtherPanel, "The other panel's")),
    ("home", msg!(PlaceHome, "User's folder")),
    ("desktop", msg!(PlaceDesktop, "Desktop")),
    ("documents", msg!(PlaceDocuments, "Documents")),
    ("downloads", msg!(PlaceDownloads, "Downloads")),
    ("pictures", msg!(PlacePictures, "Pictures")),
    ("music", msg!(PlaceMusic, "Music")),
    ("videos", msg!(PlaceVideos, "Videos")),
    ("favorites", msg!(PlaceFavorites, "Favorites")),
    ("recent", msg!(PlaceRecent, "Recent documents")),
    ("sendTo", msg!(PlaceSendTo, "Send to")),
    ("templates", msg!(PlaceTemplates, "Templates")),
    ("public", msg!(PlacePublic, "Public")),
    ("startMenu", msg!(PlaceStartMenu, "Start menu")),
    ("startup", msg!(PlaceStartup, "Startup")),
    ("appData", msg!(PlaceAppData, "Programs' settings")),
    (
        "localAppData",
        msg!(PlaceLocalAppData, "Programs' data (local)"),
    ),
    ("publicDesktop", msg!(PlacePublicDesktop, "Public desktop")),
    (
        "publicDocuments",
        msg!(PlacePublicDocuments, "Public documents"),
    ),
    (
        "publicPictures",
        msg!(PlacePublicPictures, "Public pictures"),
    ),
    ("publicMusic", msg!(PlacePublicMusic, "Public music")),
    ("publicVideos", msg!(PlacePublicVideos, "Public videos")),
    (
        "commonStartMenu",
        msg!(PlaceCommonStartMenu, "Common start menu"),
    ),
    ("programData", msg!(PlaceProgramData, "ProgramData")),
    ("programFiles", msg!(PlaceProgramFiles, "Program Files")),
    (
        "programFilesX86",
        msg!(PlaceProgramFilesX86, "Program Files (x86)"),
    ),
    ("windows", msg!(PlaceWindows, "Windows")),
    ("fonts", msg!(PlaceFonts, "Fonts")),
    ("", msg!(PlaceNone, "(not chosen)")),
];

/// The name of the special folder `id`; one this version does not know by its id.
pub(super) fn special_name(id: &str) -> String {
    (SPECIAL_NAMES.iter())
        .find(|(known, _)| *known == id)
        .map_or_else(|| id.to_string(), |(_, name)| name.to_string())
}

/// The link the dialog is open on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkEdit {
    place: MenuPlace,
    /// Its place among its submenu's links.
    at: usize,
    new: bool,
    /// As it was.
    link: DriveLink,
}

/// The kinds the dialog offers for `link`: the registry's where there is one, or when it is that.
fn kinds(link: &DriveLink) -> Vec<LinkKind> {
    let own = LinkKind::of(link);
    (KINDS.iter())
        .map(|(kind, ..)| *kind)
        .filter(|kind| *kind != LinkKind::Registry || READS_REGISTRY || own == *kind)
        .collect()
}

/// The special folders it offers: this system's, and the link's own when another system named it.
fn specials(link: &DriveLink) -> Vec<&str> {
    let mut offered = vec![OTHER_PANEL];
    offered.extend(SPECIAL_FOLDERS);
    let own = link.target.as_str();
    if LinkKind::of(link) == LinkKind::Special && !offered.contains(&own) {
        offered.push(own);
    }
    offered
}

fn label(x: u16, y: u16, text: Msg) -> Item {
    Item::new(x, y, Control::Text(text.to_string()))
}

fn edit(y: u16, width: u16, text: &str) -> Item {
    Item::new(5, y, Control::Edit(LineInput::with_text(text))).wide(width)
}

fn list(x: u16, y: u16, lines: Vec<String>, chosen: Option<usize>) -> Item {
    let control = Control::DropDown {
        lines: lines.into_iter().map(ListLine::Choice).collect(),
        chosen: chosen.unwrap_or(0),
        open: None,
        caption: None,
        bottom_title: None,
    };
    Item::new(x, y, control).wide(WIDTH - 5 - SECOND)
}

fn link_form(link: &DriveLink, new: bool) -> Form {
    let own = LinkKind::of(link);
    let (kinds, specials) = (kinds(link), specials(link));
    let names = |kind: &LinkKind| {
        (KINDS.iter())
            .find(|(known, ..)| known == kind)
            .map_or_else(String::new, |(.., name)| name.to_string())
    };
    let written = if own.is_written() { &link.target } else { "" };
    let items = vec![
        label(5, 2, msg!(DriveLinkName, "&Name:")),
        edit(3, WIDTH - 24, &link.name).with_history(EditHistory::new("DriveLinkName")),
        label(WIDTH - 16, 2, msg!(DriveLinkHotkey, "&Hot key:")),
        Item::new(
            WIDTH - 16,
            3,
            Control::Masked(MaskedInput::new("X", &link.hotkey)),
        ),
        label(5, 4, msg!(DriveLinkKind, "&Goes to:")),
        list(
            5,
            5,
            kinds.iter().map(names).collect(),
            kinds.iter().position(|kind| *kind == own),
        ),
        label(SECOND, 4, msg!(DriveLinkSpecialLabel, "Special &folder:")),
        list(
            SECOND,
            5,
            specials.iter().map(|id| special_name(id)).collect(),
            specials.iter().position(|id| *id == link.target),
        ),
        label(5, 6, own.target_label()),
        edit(7, WIDTH - 10, written).with_history(EditHistory::new("DriveLink").edit_path()),
        Item::check(
            5,
            8,
            msg!(DriveLinkSeparator, "&Separator above").text(),
            link.separator,
        ),
        Item::new(0, 9, Control::Separator),
        Item::new(0, 10, Control::button(msg!(Ok, "OK").text(), true)),
        Item::new(0, 10, Control::button(msg!(Cancel, "Cancel").text(), false)),
    ];
    let title = if new {
        msg!(DriveLinkNew, "New link")
    } else {
        msg!(DriveLinkChange, "Change the link")
    };
    let mut form = Form::new(title.text(), WIDTH, 13, items);
    form.focus = NAME;
    follow_kind(&mut form, own);
    form
}

/// Only what the kind chosen takes can be filled in; the line's label says how it is written.
fn follow_kind(form: &mut Form, kind: LinkKind) {
    form.items[SPECIAL].disabled = kind != LinkKind::Special;
    form.items[TARGET].disabled = !kind.is_written();
    if let Some(Control::Text(text)) = form.control_mut(TARGET_LABEL) {
        *text = kind.target_label().to_string();
    }
}

/// After each key of the link's dialog.
pub(in crate::app) fn follow(dialog: &mut Dialog) {
    if let Dialog::Form {
        form,
        action: FormAction::DriveLink(edit),
    } = dialog
        && let Some(kind) = kinds(&edit.link).get(form.chosen(KIND))
    {
        follow_kind(form, *kind);
    }
}

/// Why a link cannot go to `target`; none: it can be.
fn refusal(kind: LinkKind, target: &str) -> Option<Msg> {
    match kind {
        LinkKind::Special | LinkKind::Menu => None,
        _ if target.is_empty() => Some(msg!(DriveLinkEmpty, "Say where the link goes")),
        LinkKind::Command if crate::plugin_host::command_prefix(target).is_none() => Some(msg!(
            DriveLinkNoPrefix,
            "A plugin's command begins with its prefix and a colon"
        )),
        LinkKind::Registry if target.matches('\\').count() < 2 => Some(msg!(
            DriveLinkNoKey,
            "A registry value is written as HKCU\\Key\\Value"
        )),
        _ => None,
    }
}

/// The link as the dialog has it now.
fn written(form: &Form, link: &DriveLink) -> (LinkKind, DriveLink) {
    let kind = (kinds(link).get(form.chosen(KIND)).copied()).unwrap_or(LinkKind::Folder);
    let target = match kind {
        LinkKind::Special => specials(link)
            .get(form.chosen(SPECIAL))
            .map_or_else(String::new, |id| (*id).to_string()),
        LinkKind::Menu => String::new(),
        _ => form.edit_text(TARGET).trim().to_string(),
    };
    let id = if LinkKind::of(link) == kind && !link.kind.is_empty() {
        link.kind.clone()
    } else {
        kind.id().to_string()
    };
    let link = DriveLink {
        name: form.edit_text(NAME).trim().to_string(),
        hotkey: form.masked_text(KEY).trim().to_string(),
        kind: id,
        target,
        separator: form.is_checked(SEPARATOR),
        links: link.links.clone(),
    };
    (kind, link)
}

impl App {
    /// Ctrl+L, Ins: a link to the menu's panel's folder after the one under the cursor, else the last.
    pub(super) fn ask_new_link(&mut self, place: MenuPlace, under: Option<usize>) {
        let panel = &self.panels[place.side.index()];
        let folder = match panel.before_plugins() {
            Some(entered) => entered.from.to_string(),
            None => panel.path.to_string(),
        };
        let at = under.map_or(self.links().len(), |at| at + 1);
        let link = DriveLink {
            kind: LinkKind::Folder.id().to_string(),
            target: folder,
            ..DriveLink::default()
        };
        self.ask_drive_link(LinkEdit {
            place,
            at,
            new: true,
            link,
        });
    }

    /// F4, Ctrl+A.
    pub(super) fn ask_change_link(&mut self, place: MenuPlace, at: usize) {
        if let Some(link) = self.links().get(at).cloned() {
            self.ask_drive_link(LinkEdit {
                place,
                at,
                new: false,
                link,
            });
        }
    }

    fn ask_drive_link(&mut self, edit: LinkEdit) {
        self.show_dialog(Dialog::Form {
            form: link_form(&edit.link, edit.new),
            action: FormAction::DriveLink(Box::new(edit)),
        });
    }

    /// OK keeps the link, the menu back with the cursor on it; Cancel the menu as it was.
    pub(in crate::app) fn finish_link(
        &mut self,
        edit: Box<LinkEdit>,
        form: &Form,
        button: Option<usize>,
    ) {
        if button != Some(OK) {
            return self.back_to_drive_menu(edit.place);
        }
        let (kind, link) = written(form, &edit.link);
        if let Some(why) = refusal(kind, &link.target) {
            return self.show_dialog(Dialog::Confirm {
                title: msg!(Error, "Error").to_string(),
                lines: vec![why.to_string()],
                buttons: vec![msg!(Ok, "OK").text()],
                focused: 0,
                danger: true,
                action: ConfirmAction::BackToDialog(Box::new(Dialog::Form {
                    form: form.clone(),
                    action: FormAction::DriveLink(edit),
                })),
            });
        }
        let (at, new) = (edit.at, edit.new);
        if let Some(links) = self.change_links(at) {
            match links.get_mut(at) {
                Some(known) if !new => *known = link,
                _ => links.insert(at.min(links.len()), link),
            }
        }
        self.back_to_drive_menu(edit.place);
    }
}

#[cfg(test)]
#[path = "link_form_tests.rs"]
mod tests;
