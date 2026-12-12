//! Ctrl+A on Unix: far2l's "Attributes" dialog (`far2l/src/setattr.cpp`, ADR-0011 §2 and ADR-0017's
//! far2l addendum) for the item under the cursor or the selection. What it starts with (far2l's
//! `ShellSetFileAttributes`): the info line (`file`'s word on the object, a link's target to edit, the
//! selection counted), the owner and the group from the system's lists, the permission boxes and their
//! octal, chattr's immutable and append, the access, modification and status change times. Its rules
//! after each key are `rules`'s (far2l's `SetAttrDlgProc`); "Set" runs as the task FAR's dialog runs.

mod apply;
pub mod layout;
mod rules;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_link_target;

use crate::lang::{Msg, msg};
use std::time::SystemTime;

use super::Target;
use crate::app::drive::actions::MenuPlace;
use crate::app::form::Control;
use crate::jobs::attributes::times::TimeFormat;
use crate::platform::files::{self, Accounts};

pub use rules::{follow, text_click};

/// The boxes: nine permission bits, set-user-ID, set-group-ID, sticky, immutable, append.
pub const BOXES: usize = 14;
/// The permission bit of each box (far2l's `AP`); chattr's two have none.
pub const MODE_BITS: [u32; 12] = [
    0o400, 0o200, 0o100, 0o040, 0o020, 0o010, 0o004, 0o002, 0o001, 0o4000, 0o2000, 0o1000,
];
const IMMUTABLE: usize = 12;
const APPEND: usize = 13;
/// A link's button goes round these (far2l's `SymlinkButtonTitles`), starting at its target.
pub const INFO_TITLES: [Msg; 3] = [
    msg!(AttrObjectButton, "Ob&ject: "),
    msg!(AttrInfoButton, "&Info:   "),
    msg!(AttrSymlinkButton, "S&ymlink:"),
];
/// A selection whose owners (or groups) differ (far2l's `SetAttrOwnerMultiple`).
const MULTIPLE: Msg = msg!(AttrMultipleValues, "(multiple values)");

/// An owner or a group as far2l's lists show it: by name, or by "id: name" with "Show Uid / Gid".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    /// The lines of each list (`ListPwGrEnt`), "(multiple values)" first for a selection.
    pub names: Vec<String>,
    pub ids: Vec<String>,
    /// Each list's line the dialog starts at.
    pub start: usize,
    pub start_id: usize,
}

/// far2l's time field (`ConvertDate` 12 long): to the millisecond, where FAR's goes to the
/// ten-millionth of a second.
pub fn time_mask(format: TimeFormat) -> String {
    let (t, d) = (format.time_separator, format.decimal_separator);
    format!("99{t}99{t}99{d}999")
}

/// A time's date and time as far2l's fields show it (local time, milliseconds).
pub fn show_time(time: Option<SystemTime>, format: TimeFormat) -> (String, String) {
    let (date, time) = crate::jobs::attributes::times::show(time, false, format);
    (date, time.chars().take(12).collect())
}

/// far2l's time field as the task reads FAR's (to the ten-millionth): the milliseconds given padded
/// with zeros; a blank fraction stays blank (the object's own is kept).
pub fn ticks_field(time: &str) -> String {
    let (head, fraction): (String, String) = (
        time.chars().take(9).collect(),
        time.chars().skip(9).collect(),
    );
    let fill = if fraction.trim().is_empty() {
        "    "
    } else {
        "0000"
    };
    format!("{head}{fraction}{fill}")
}

/// far2l's "id: name" (`MakeFileOwnerGroupIDShowStr`, six places for the number).
fn with_id(id: u32, name: &str) -> String {
    format!("{id:>6}: {name}")
}

impl Names {
    /// The lists of the system's `accounts` and the selection's own (`ids` with their names: a number
    /// no account has stands for itself).
    fn new(accounts: &[(u32, String)], own: &[(u32, Option<String>)]) -> Self {
        let multiple = own.len() > 1;
        let mut names: Vec<String> = accounts.iter().map(|(_, name)| name.clone()).collect();
        let mut ids: Vec<String> = (accounts.iter())
            .map(|(id, name)| with_id(*id, name))
            .collect();
        ids.sort();
        let shown = |(id, name): &(u32, Option<String>)| {
            let name = name.clone().unwrap_or_else(|| id.to_string());
            (with_id(*id, &name), name)
        };
        let first = shown(&own[0]);
        let same = own.iter().all(|one| shown(one) == first);
        let (start_id, start) = if same {
            first
        } else {
            (MULTIPLE.to_string(), MULTIPLE.to_string())
        };
        for (list, wanted) in [(&mut names, &start), (&mut ids, &start_id)] {
            if !list.contains(wanted) {
                list.insert(0, wanted.clone());
            }
            if multiple && wanted.as_str() != MULTIPLE.text() {
                list.insert(0, MULTIPLE.to_string());
            }
        }
        let at = |list: &[String], wanted: &str| list.iter().position(|line| line == wanted);
        Self {
            start: at(&names, &start).unwrap_or(0),
            start_id: at(&ids, &start_id).unwrap_or(0),
            names,
            ids,
        }
    }

    pub fn lines(&self, show_id: bool) -> &[String] {
        if show_id { &self.ids } else { &self.names }
    }

    pub fn start(&self, show_id: bool) -> usize {
        if show_id { self.start_id } else { self.start }
    }

    /// The list as it starts.
    pub fn control(&self, show_id: bool) -> Control {
        let mut control = layout::list(self.lines(show_id));
        if let Control::DropDown { chosen, .. } = &mut control {
            *chosen = self.start(show_id);
        }
        control
    }

    /// The name a line stands for (far2l's `FileOwnerGroupIDShowNameSanitize`); none for "(multiple
    /// values)".
    pub fn name_of(line: &str) -> Option<&str> {
        if line == MULTIPLE || line.is_empty() {
            return None;
        }
        Some(line.split_once(": ").map_or(line, |(_, name)| name))
    }
}

/// What the dialog was opened with and what it keeps between keys (far2l's `SetAttrDlgParam`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnixSession {
    pub targets: Vec<Target>,
    /// The boxes as they start (far2l's `OriginalCBAttr0`): `None` is `[?]`.
    pub start: [Option<bool>; BOXES],
    /// Which boxes go round through `[?]` as they start (`OriginalCBFlag`).
    pub three: [bool; BOXES],
    /// The boxes as the user last left them (`OriginalCBAttr`), and which they changed (`OriginalCBAttr2`).
    pub kept: [Option<bool>; BOXES],
    pub touched: [bool; BOXES],
    pub owner: Names,
    pub group: Names,
    /// "Show Uid / Gid".
    pub show_id: bool,
    /// The lists changed by hand since they were last set (far2l's `OwnerChanged`, `GroupChanged`).
    pub owner_changed: bool,
    pub group_changed: bool,
    /// Access, modification and status change as they start; blank for a selection.
    pub times: [Option<SystemTime>; 3],
    /// The lines given a time by hand or by a button (far2l's `OAccessTime`...): only those are set.
    pub touched_times: [bool; 3],
    pub subfolders: bool,
    /// The one selected link's target as it was read.
    pub link: Option<String>,
    /// The link's target as the user left it (far2l's `SymLink`) and the button's turn.
    pub symlink: String,
    pub info_turn: usize,
    /// The info line as it starts.
    pub info: String,
    /// The fields as the last key left them, to tell what the next key changed.
    pub seen: rules::Seen,
    pub shown_name: String,
    pub format: TimeFormat,
    pub from_menu: Option<MenuPlace>,
}

/// The kinds of file a selection's line counts (far2l's `SetAttrInfoSel...`).
#[derive(Default)]
struct Counts {
    devices: usize,
    folders: usize,
    links_to_folders: usize,
    links_to_files: usize,
}

/// A device's kind (far2l's `FileFilterAttrDev...`), from the mode's kind of file.
fn device_kind(mode: u32) -> Option<&'static str> {
    match mode & 0o170_000 {
        0o020_000 => Some(msg!(AttrCharDevice, "Char device").text()),
        0o060_000 => Some(msg!(AttrBlockDevice, "Block device").text()),
        0o010_000 => Some("FIFO"),
        0o140_000 => Some(msg!(AttrSocket, "Socket").text()),
        _ => None,
    }
}

impl UnixSession {
    /// far2l's start for `targets`, read off the screen's thread: the system's users and groups and
    /// `file`'s word on one object are read here.
    pub fn new(
        targets: Vec<Target>,
        shown_name: String,
        from_menu: Option<MenuPlace>,
        format: TimeFormat,
    ) -> Self {
        let accounts = files::accounts();
        Self::with_accounts(targets, shown_name, from_menu, format, &accounts)
    }

    pub fn with_accounts(
        targets: Vec<Target>,
        shown_name: String,
        from_menu: Option<MenuPlace>,
        format: TimeFormat,
        accounts: &Accounts,
    ) -> Self {
        let none = crate::platform::files::UnixFacts {
            mode: 0,
            uid: 0,
            gid: 0,
            group: None,
            flags: None,
        };
        let facts = |target: &Target| target.properties.unix.clone().unwrap_or(none.clone());
        let owners: Vec<(u32, Option<String>)> = (targets.iter())
            .map(|target| (facts(target).uid, target.properties.owner.clone()))
            .collect();
        let groups: Vec<(u32, Option<String>)> = (targets.iter())
            .map(|target| {
                let facts = facts(target);
                (facts.gid, facts.group)
            })
            .collect();
        let (start, three) = starting_boxes(&targets);
        let single = targets.len() == 1;
        let first = &targets[0].properties;
        let times = if single {
            [
                first.times.accessed,
                first.times.modified,
                first.times.changed,
            ]
        } else {
            [None; 3]
        };
        let link = (single && first.attributes.is_link())
            .then(|| first.link.as_ref().map(|link| link.target.clone()))
            .flatten();
        let info = match &link {
            Some(target) => target.clone(),
            None if single => device_kind(first.attributes.unix_mode())
                .map(str::to_string)
                .or_else(|| files::file_description(&targets[0].path))
                .unwrap_or_default(),
            None => selection_line(&targets),
        };
        Self {
            owner: Names::new(&accounts.users, &owners),
            group: Names::new(&accounts.groups, &groups),
            start,
            three,
            kept: start,
            touched: [false; BOXES],
            show_id: false,
            owner_changed: false,
            group_changed: false,
            times,
            touched_times: [false; 3],
            subfolders: false,
            symlink: link.clone().unwrap_or_default(),
            link,
            info_turn: 0,
            info,
            seen: rules::Seen::default(),
            shown_name,
            format,
            from_menu,
            targets,
        }
    }

    pub fn folders(&self) -> bool {
        (self.targets.iter()).any(|target| target.properties.attributes.is_directory())
    }

    /// A link among the objects (far2l shows its note on links then).
    pub fn links(&self) -> bool {
        (self.targets.iter()).any(|target| target.properties.attributes.is_link())
    }

    /// Whether chattr's flags of every object could be read (far2l disables them otherwise).
    pub fn flags_readable(&self) -> bool {
        (self.targets.iter()).all(|target| {
            (target.properties.unix.as_ref()).is_some_and(|facts| facts.flags.is_some())
        })
    }

    /// far2l's octal of the boxes (`SetAttrCalcBitsCharFromModeCheckBoxes`): special, user, group,
    /// others; `-` for a digit one of whose boxes is `[?]`.
    pub fn octal_of(&self, boxes: &[Option<bool>; BOXES]) -> String {
        // Each digit's boxes by its 1, 2 and 4: run/sticky, write/set-group-ID, read/set-user-ID.
        let digits = [[11, 10, 9], [2, 1, 0], [5, 4, 3], [8, 7, 6]];
        (digits.iter())
            .map(|places| {
                let mut digit = 0u8;
                for (power, at) in places.iter().enumerate() {
                    match boxes[*at] {
                        None => return '-',
                        Some(true) => digit += 1 << power,
                        Some(false) => {}
                    }
                }
                char::from(b'0' + digit)
            })
            .collect()
    }
}

/// far2l's starting boxes: one object shows what it has, with two states; a selection shows `[?]`
/// where some have it, and its boxes go round through `[?]` when some do or a folder is among them.
fn starting_boxes(targets: &[Target]) -> ([Option<bool>; BOXES], [bool; BOXES]) {
    let has = |target: &Target, at: usize| {
        let facts = target.properties.unix.as_ref();
        match at {
            IMMUTABLE => facts
                .and_then(|facts| facts.flags)
                .is_some_and(|flags| flags.immutable),
            APPEND => facts
                .and_then(|facts| facts.flags)
                .is_some_and(|flags| flags.append),
            bit => facts.is_some_and(|facts| facts.mode & MODE_BITS[bit] != 0),
        }
    };
    let mut start = [None; BOXES];
    let mut three = [false; BOXES];
    let folders = targets.len() > 1
        && (targets.iter()).any(|target| target.properties.attributes.is_directory());
    for at in 0..BOXES {
        let count = targets.iter().filter(|target| has(target, at)).count();
        start[at] = match count {
            0 => Some(false),
            all if all == targets.len() => Some(true),
            _ => None,
        };
        three[at] = folders || start[at].is_none();
    }
    (start, three)
}

/// A selection's info line (far2l's `SetAttrInfoSelAll` and the kinds after it).
fn selection_line(targets: &[Target]) -> String {
    let mut counts = Counts::default();
    for target in targets {
        let attributes = target.properties.attributes;
        match (attributes.is_directory(), attributes.is_link()) {
            (true, true) => counts.links_to_folders += 1,
            (true, false) => counts.folders += 1,
            (false, true) => counts.links_to_files += 1,
            (false, false) if device_kind(attributes.unix_mode()).is_some() => counts.devices += 1,
            (false, false) => {}
        }
    }
    let files = targets.len()
        - counts.devices
        - counts.folders
        - counts.links_to_folders
        - counts.links_to_files;
    let parts = [
        (msg!(AttrCountDevices, "devices"), counts.devices),
        (msg!(AttrCountDirs, "dirs"), counts.folders),
        (msg!(AttrCountFiles, "files"), files),
        (
            msg!(AttrCountDirLinks, "symlinks to dirs"),
            counts.links_to_folders,
        ),
        (
            msg!(AttrCountFileLinks, "symlinks to files"),
            counts.links_to_files,
        ),
    ];
    let mut line = msg!(AttrSelectedItems, "selected {0} items").fill(&[&targets.len()]);
    let mut separator = " (";
    for (kind, count) in parts.iter().filter(|(_, count)| *count > 0) {
        line.push_str(&format!("{separator}{kind}: {count}"));
        separator = ", ";
    }
    line.push(')');
    line
}
