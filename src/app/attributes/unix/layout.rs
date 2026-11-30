//! The items of far2l's "Attributes" dialog at `far2l/src/setattr.cpp`'s places (`DlgX` 70, `DlgY` 26,
//! its `SETATTRDLG` order less the double box): the info line, owner and group, the permissions with
//! their octal, chattr's flags, the three times, "Process subfolders", the note on links. Each box,
//! list and field has a mark before it (far2l's `_CHMARK`) that shows `*` once it differs from the start.

use super::{BOXES, UnixSession};
use crate::app::form::{Control, Form, Item, ListLine, Place};
use crate::app::line_input::LineInput;
use crate::app::masked_input::MaskedInput;
use crate::app::text_cut::truncate_center;
use crate::lang::msg;

pub const WIDTH: u16 = 70;
const HEIGHT: u16 = 26;
/// far2l's `ColX2Of3`: the second of three columns.
const COLUMN_2: u16 = 5 + (WIDTH - 3) / 3;

pub const INFO_BUTTON: usize = 3;
pub const INFO: usize = 5;
pub const OWNER: usize = 9;
pub const GROUP: usize = 12;
pub const SHOW_ID: usize = 13;
pub const OWNER_ORIGINAL: usize = 14;
/// The octal's start, shown left of the field (far2l's `SA_TEXT_MODE_OCTAL_ORIGINAL`).
#[cfg(test)]
pub const OCTAL_START: usize = 46;
pub const OCTAL: usize = 48;
pub const MODE_ORIGINAL: usize = 49;
/// The label of each time line: access, modification, status change.
pub const TIME_LABELS: [usize; 3] = [57, 62, 67];
pub const ORIGINAL: usize = 72;
pub const CURRENT: usize = 73;
pub const BLANK: usize = 74;
#[cfg(test)]
pub const SEPARATOR_4: usize = 75;
pub const SUBFOLDERS: usize = 76;
pub const SET: usize = 80;

/// The box of each permission bit and chattr flag, in [`BOXES`]' order: the user's, the group's and
/// the others' read, write and run, set-user-ID, set-group-ID, sticky, immutable, append.
pub const BOX_ITEMS: [usize; BOXES] = [20, 22, 24, 27, 29, 31, 34, 36, 38, 40, 42, 44, 52, 54];

/// The date field of time line `row` (access, modification, status change); its time is two on.
pub const fn date(row: usize) -> usize {
    TIME_LABELS[row] + 2
}

pub const fn time(row: usize) -> usize {
    TIME_LABELS[row] + 4
}

/// The labels of the boxes (far2l's `SetAttrAccess...`, `SetAttrSUID`...); the last two are shown in
/// the language chosen (`AttrImmutable`, `AttrAppendOnly`).
const BOX_LABELS: [&str; BOXES] = [
    "&R",
    "&W",
    "&X",
    "R",
    "W",
    "X",
    "R",
    "W",
    "X",
    "&SUID",
    "SGID",
    "Sticky",
    "Im&mutable",
    "&Append",
];

fn text(x: u16, y: u16, text: &str) -> Item {
    Item::new(x, y, Control::Text(text.to_string()))
}

/// far2l's `_CHMARK` before a box, a list or a field: blank, `*` once it differs from the start.
fn mark(x: u16, y: u16) -> Item {
    text(x, y, "")
}

fn titled(y: u16, title: &str) -> Item {
    let control = Control::TitledSeparator {
        double: false,
        title: title.to_string(),
        left: false,
    };
    Item::new(0, y, control)
}

fn button(x: u16, y: u16, label: &str) -> Item {
    let control = Control::Button {
        label: label.to_string(),
        default: false,
    };
    Item::new(x, y, control).placed(Place::At)
}

fn centred_button(y: u16, label: &str, default: bool) -> Item {
    let control = Control::Button {
        label: label.to_string(),
        default,
    };
    Item::new(0, y, control)
}

/// A list's lines: the names, `&` shown as it is (far2l's `DIF_LISTNOAMPERSAND`).
pub fn list(names: &[String]) -> Control {
    let lines = names
        .iter()
        .map(|name| ListLine::Choice(name.replace('&', "&&")));
    Control::DropDown {
        lines: lines.collect(),
        chosen: 0,
        open: None,
        caption: None,
        bottom_title: None,
    }
}

/// The dialog as far2l first shows it for `session`.
pub fn main_form(session: &UnixSession) -> Form {
    let folders = session.folders();
    let explain = folders || session.links();
    let shift = if folders { 2 } else { 0 };
    let lower = if explain { 2 } else { 0 };
    let height = HEIGHT + shift + lower;
    let mut items = header(session);
    items.extend(ownership(session));
    items.extend(permissions(session));
    items.extend(flags(session));
    items.extend(time_items(session));
    items.push(Item::new(0, 22, Control::Separator).hidden(!folders));
    let subfolders = Control::Check {
        label: msg!(SetAttrSubfolders, "Process sub&folders").to_string(),
        checked: false,
    };
    items.push(
        Item::new(5, 23, subfolders)
            .hidden(!folders)
            .disabled(!folders),
    );
    items.push(Item::new(0, 22 + shift, Control::Separator));
    let notes = [
        msg!(
            TrForSymlinksAllTimesOwnership,
            "For symlinks all times, ownership, permissions,..."
        )
        .text(),
        msg!(
            TrAreDisplayedAndWillBe,
            "  are displayed and will be modified for the original object"
        )
        .text(),
    ];
    for (at, note) in notes.iter().enumerate() {
        let y = 23 + shift + u16::try_from(at).unwrap_or(0);
        items.push(text(5, y, note).hidden(!explain).disabled(true));
    }
    items.push(centred_button(
        23 + shift + lower,
        msg!(SetAttrSet, "Set").text(),
        true,
    ));
    items.push(centred_button(
        23 + shift + lower,
        msg!(Cancel, "Cancel").text(),
        false,
    ));
    let mut form = Form::new(
        msg!(SetAttrTitle, "Attributes").text(),
        WIDTH,
        height,
        items,
    );
    form.focus = if session.link.is_some() {
        INFO_BUTTON
    } else {
        BOX_ITEMS[12]
    };
    if !session.flags_readable() {
        form.focus = INFO;
    }
    for (at, index) in BOX_ITEMS.iter().enumerate() {
        form.set_tristate(*index, session.start[at]);
        form.set_three_state(*index, session.three[at]);
    }
    form
}

/// "Change file attributes for", the name, the info line (a link's target to edit, with its button).
fn header(session: &UnixSession) -> Vec<Item> {
    let title = msg!(SetAttrFor, "Change file attributes for").text();
    let centred = |text: &str| (WIDTH - u16::try_from(text.chars().count()).unwrap_or(0)) / 2;
    let name = if session.targets.len() > 1 {
        msg!(SetAttrSelectedObjects, "selected objects").to_string()
    } else {
        truncate_center(&session.shown_name, usize::from(WIDTH - 10))
    };
    // A link's line: its button goes round its target, the object it leads to and that one's kind.
    let info = match &session.link {
        Some(_) => Item::new(5, 5, info_button(super::INFO_TITLES[2].text())).placed(Place::At),
        None => text(5, 5, msg!(AttrInfo, "&Info:").text()),
    };
    let edit = Item::new(
        19,
        5,
        Control::Edit(LineInput::with_text(session.info.as_str())),
    )
    .wide(WIDTH - 6 - 19 + 1);
    let edit = if session.link.is_some() {
        edit
    } else {
        edit.read_only()
    };
    vec![
        text(centred(title), 2, title),
        Item::new(centred(&name), 3, Control::Label(name)),
        Item::new(0, 4, Control::Separator),
        info,
        mark(18, 5),
        edit,
    ]
}

fn info_button(label: &str) -> Control {
    Control::Button {
        label: label.to_string(),
        default: false,
    }
}

/// " Ownership (chown) ": the owner's and the group's lists, "Show Uid / Gid", Original.
fn ownership(session: &UnixSession) -> Vec<Item> {
    let wide = WIDTH - 6 - 19 + 1;
    let show_id = Control::Check {
        label: msg!(AttrShowUidGid, "Show Ui&d / Gid").to_string(),
        checked: session.show_id,
    };
    vec![
        titled(6, msg!(AttrOwnership, " Ownership (chown) ").text()),
        text(5, 7, msg!(AttrOwner, "Own&er:").text()),
        mark(18, 7),
        Item::new(19, 7, session.owner.control(session.show_id)).wide(wide),
        text(5, 8, msg!(AttrGroup, "Grou&p:").text()),
        mark(18, 8),
        Item::new(19, 8, session.group.control(session.show_id)).wide(wide),
        Item::new(5, 9, show_id),
        button(53, 9, msg!(AttrOriginalOwner, "Original").text()),
    ]
}

/// " Permissions (chmod) ": the user's, the group's and the others' read, write and run, set-user-ID,
/// set-group-ID and sticky, the octal (`SUGO`) and Original.
fn permissions(session: &UnixSession) -> Vec<Item> {
    let mut items = vec![
        titled(10, msg!(AttrPermissions, " Permissions (chmod) ").text()),
        Item::new(39, 11, Control::VLine(3)),
        Item::new(52, 11, Control::VLine(3)),
    ];
    for (row, label) in [
        msg!(AttrUser, "User:").text(),
        msg!(AttrGroupRow, "Group:").text(),
        msg!(AttrOther, "Other:").text(),
    ]
    .iter()
    .enumerate()
    {
        let y = 11 + u16::try_from(row).unwrap_or(0);
        items.push(text(5, y, label));
        for column in 0..3 {
            let x = 18 + 7 * u16::try_from(column).unwrap_or(0);
            items.push(mark(x, y));
            items.push(tristate(x + 1, y, BOX_LABELS[row * 3 + column]));
        }
    }
    for (at, label) in BOX_LABELS[9..12].iter().enumerate() {
        let y = 11 + u16::try_from(at).unwrap_or(0);
        items.push(mark(40, y));
        items.push(tristate(41, y, label));
    }
    let octal = session.octal_of(&session.start);
    // Its "SUGO" over the four digits (columns 60-63) whatever the label's length (L4).
    let octal_label = msg!(AttrOctal, "O&ctal: SUGO");
    let octal_x = 64u16.saturating_sub(crate::app::form::shown_width(&octal_label));
    items.push(text(octal_x, 11, octal_label.text()));
    items.push(text(54, 12, &octal));
    items.push(mark(59, 12));
    items.push(Item::new(
        60,
        12,
        Control::Masked(MaskedInput::new("####", &octal)),
    ));
    items.push(button(53, 13, msg!(AttrOriginalMode, "Ori&ginal").text()));
    items
}

fn tristate(x: u16, y: u16, label: &str) -> Item {
    let control = Control::Tristate {
        label: label.to_string(),
        state: Some(false),
        three: false,
    };
    Item::new(x, y, control)
}

/// " Attributes / Flags (chattr / chflags) ": immutable and append; disabled when they cannot be read.
fn flags(session: &UnixSession) -> Vec<Item> {
    let disabled = !session.flags_readable();
    vec![
        titled(
            14,
            msg!(AttrFlags, " Attributes / Flags (chattr / chflags) ").text(),
        ),
        mark(5, 15).disabled(disabled),
        tristate(6, 15, msg!(AttrImmutable, "Im&mutable").text()).disabled(disabled),
        mark(COLUMN_2, 15).disabled(disabled),
        tristate(COLUMN_2 + 1, 15, msg!(AttrAppendOnly, "&Append").text()).disabled(disabled),
    ]
}

/// The times' title, the three lines (the status change read only), Original / Current / Blank.
fn time_items(session: &UnixSession) -> Vec<Item> {
    let format = session.format;
    let (date_x, time_x) = (WIDTH - 29, WIDTH - 17);
    let mut items = vec![
        Item::new(0, 16, Control::Separator),
        // far2l's `SetAttrTimeTitle*`: "DD.MM.YYYYY hh:mm:ss.ms".
        text(
            date_x,
            17,
            &format!(
                "{} {}{}ms",
                format.date_title(),
                format.time_title(),
                format.decimal_separator
            ),
        ),
    ];
    let labels = [
        msg!(AttrLastAccessTime, "Last access time").text(),
        msg!(AttrLastModificationTime, "Last modification &time").text(),
        msg!(AttrLastStatusChangeTime, "Last status change time").text(),
    ];
    for (row, label) in labels.iter().enumerate() {
        let y = 18 + u16::try_from(row).unwrap_or(0);
        let (date, time) = super::show_time(session.times[row], format);
        let date = Item::new(
            date_x,
            y,
            Control::Masked(MaskedInput::new(&format.date_mask(), &date)),
        );
        let time = Item::new(
            time_x,
            y,
            Control::Masked(MaskedInput::new(&super::time_mask(format), &time)),
        );
        let status = row == 2;
        items.extend([
            text(5, y, label),
            mark(date_x - 1, y),
            if status { date.read_only() } else { date },
            mark(time_x - 1, y),
            if status { time.read_only() } else { time },
        ]);
    }
    let multiple = session.targets.len() > 1;
    items.push(
        centred_button(21, msg!(SetAttrOriginal, "&Original").text(), false).disabled(multiple),
    );
    items.push(centred_button(
        21,
        msg!(SetAttrCurrent, "Curre&nt").text(),
        false,
    ));
    items.push(centred_button(
        21,
        msg!(SetAttrBlank, "&Blank").text(),
        false,
    ));
    items
}
