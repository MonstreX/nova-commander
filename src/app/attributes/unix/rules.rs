//! far2l's dialog's rules after each key (`SetAttrDlgProc`): a box changed rewrites the octal and an
//! octal typed sets the boxes; `*` marks what differs from the start; "Show Uid / Gid" turns both lists
//! to "id: name" and back, each at its start; "Process subfolders" turns every box to three states and
//! blanks what the user did not change, and back. The buttons that keep the dialog open are here too.

use std::time::SystemTime;

use super::layout::{self, BOX_ITEMS, GROUP, INFO, OCTAL, OWNER, SHOW_ID, SUBFOLDERS};
use super::{BOXES, Names, UnixSession};
use crate::app::dialog::{Dialog, FormAction};
use crate::app::form::{Control, Form};
use crate::app::masked_input::MaskedInput;

/// The fields as the last key left them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    pub boxes: [Option<bool>; BOXES],
    pub octal: String,
    /// Each list's chosen line, and whether it shows blank.
    pub owner: (usize, bool),
    pub group: (usize, bool),
    pub show_id: bool,
    pub subfolders: bool,
    pub times: [(String, String); 3],
}

fn boxes(form: &Form) -> [Option<bool>; BOXES] {
    std::array::from_fn(|at| form.tristate(BOX_ITEMS[at]))
}

/// A list's chosen line, and whether it shows blank (far2l's text set to "").
fn list_state(form: &Form, index: usize) -> (usize, bool) {
    let blank = matches!(
        form.control(index),
        Some(Control::DropDown { caption: Some(caption), .. }) if caption.is_empty()
    );
    (form.chosen(index), blank)
}

/// A list's line as it shows: its chosen line, or blank.
pub fn list_text<'a>(form: &Form, index: usize, names: &'a Names, show_id: bool) -> &'a str {
    let (chosen, blank) = list_state(form, index);
    if blank {
        return "";
    }
    names.lines(show_id).get(chosen).map_or("", String::as_str)
}

/// Shows a list at `chosen`, or blank.
fn set_list(form: &mut Form, index: usize, to: Option<usize>) {
    if let Some(Control::DropDown {
        chosen, caption, ..
    }) = form.control_mut(index)
    {
        match to {
            Some(line) => {
                *chosen = line;
                *caption = None;
            }
            None => *caption = Some(String::new()),
        }
    }
}

fn set_text(form: &mut Form, index: usize, to: &str) {
    if let Some(Control::Text(text) | Control::Button { label: text, .. }) = form.control_mut(index)
    {
        *text = to.to_string();
    }
}

/// far2l's `_CHMARK` before item `index`.
fn set_mark(form: &mut Form, index: usize, changed: bool) {
    set_text(form, index - 1, if changed { "*" } else { "" });
}

/// The dialog's rules after a key or a click.
pub fn follow(dialog: &mut Dialog) {
    if let Dialog::Form {
        form,
        action: FormAction::UnixAttributes(session),
    } = dialog
    {
        step(form, session);
    }
}

fn step(form: &mut Form, session: &mut UnixSession) {
    let now = boxes(form);
    if now != session.seen.boxes {
        // far2l's `DN_BTNCLICK` of a box: kept as the user left it, and the octal written again.
        for at in (0..BOXES).filter(|at| now[*at] != session.seen.boxes[*at]) {
            session.kept[at] = now[at];
            session.touched[at] = true;
        }
        form.set_masked_text(OCTAL, &session.octal_of(&now));
    } else if form.masked_text(OCTAL) != session.seen.octal {
        boxes_from_octal(form);
    }
    for (index, changed, seen) in [
        (OWNER, &mut session.owner_changed, session.seen.owner),
        (GROUP, &mut session.group_changed, session.seen.group),
    ] {
        let state = list_state(form, index);
        if state.0 != seen.0 {
            // A line chosen in a blank list shows it.
            set_list(form, index, Some(state.0));
            *changed = true;
        }
    }
    if form.is_checked(SHOW_ID) != session.seen.show_id {
        switch_ids(form, session);
    }
    if form.is_checked(SUBFOLDERS) != session.seen.subfolders {
        subfolders(form, session);
    }
    for row in 0..3 {
        let fields = (
            form.masked_text(layout::date(row)),
            form.masked_text(layout::time(row)),
        );
        session.touched_times[row] |= fields != session.seen.times[row];
    }
    marks(form, session);
    remember(form, session);
}

/// far2l's `SetAttrGetModeCheckBoxesFromChar`: each digit of the octal sets its three boxes; anything
/// else puts them at `[?]`.
fn boxes_from_octal(form: &mut Form) {
    let text: Vec<char> = form.masked_text(OCTAL).chars().collect();
    // The boxes of each digit by its 1, 2 and 4, as `octal_of`.
    let digits = [[11, 10, 9], [2, 1, 0], [5, 4, 3], [8, 7, 6]];
    for (place, boxes) in digits.iter().enumerate() {
        let digit = text.get(place).and_then(|ch| ch.to_digit(8));
        for (power, at) in boxes.iter().enumerate() {
            let state = digit.map(|digit| digit & (1 << power) != 0);
            form.set_tristate(BOX_ITEMS[*at], state);
        }
    }
}

/// "Show Uid / Gid": both lists by "id: name" or by name, each back at its start.
fn switch_ids(form: &mut Form, session: &mut UnixSession) {
    session.show_id = form.is_checked(SHOW_ID);
    for (index, names) in [(OWNER, &session.owner), (GROUP, &session.group)] {
        if let Some(control) = form.control_mut(index) {
            *control = names.control(session.show_id);
        }
    }
    session.owner_changed = false;
    session.group_changed = false;
}

/// Owner and group back at their start (far2l's owner "Original").
pub fn owner_original(form: &mut Form, session: &mut UnixSession) {
    set_list(form, OWNER, Some(session.owner.start(session.show_id)));
    set_list(form, GROUP, Some(session.group.start(session.show_id)));
    session.owner_changed = false;
    session.group_changed = false;
    marks(form, session);
    remember(form, session);
}

/// The boxes back at their start, none changed by hand (far2l's permissions "Original").
pub fn mode_original(form: &mut Form, session: &mut UnixSession) {
    for at in 0..BOXES {
        session.touched[at] = false;
        form.set_three_state(BOX_ITEMS[at], session.three[at]);
        form.set_tristate(BOX_ITEMS[at], session.start[at]);
    }
    form.set_masked_text(OCTAL, &session.octal_of(&session.start));
    form.focus_item(OCTAL);
    marks(form, session);
    remember(form, session);
}

/// far2l's times' Original (the object's own, none changed), Current and Blank (access and
/// modification now or blank, both to be set; the status change is the system's).
pub fn set_times(form: &mut Form, session: &mut UnixSession, button: usize) {
    let now = SystemTime::now();
    let rows = if button == layout::ORIGINAL {
        0..3
    } else {
        0..2
    };
    for row in rows {
        let time = match button {
            layout::ORIGINAL => session.times[row],
            layout::CURRENT => Some(now),
            _ => None,
        };
        show_time(form, session, row, time);
    }
    session.touched_times = [button != layout::ORIGINAL; 3];
    form.focus_item(layout::date(0));
    marks(form, session);
    remember(form, session);
}

fn show_time(form: &mut Form, session: &UnixSession, row: usize, time: Option<SystemTime>) {
    let (date, time) = super::show_time(time, session.format);
    form.set_masked_text(layout::date(row), &date);
    form.set_masked_text(layout::time(row), &time);
}

/// far2l's "Process subfolders": on, every box goes round through `[?]` (a single folder's all, a
/// selection's not changed by hand) and shows `[?]` where not changed by hand; the lists not changed go
/// blank, and a folder's times not changed too. Off, all is back as the user left it.
fn subfolders(form: &mut Form, session: &mut UnixSession) {
    let on = form.is_checked(SUBFOLDERS);
    session.subfolders = on;
    let folder = session.targets.len() == 1;
    for at in 0..BOXES {
        let index = BOX_ITEMS[at];
        if on {
            if folder || !session.touched[at] {
                form.set_three_state(index, true);
            }
            if !session.touched[at] {
                form.set_tristate(index, None);
            }
        } else {
            form.set_three_state(index, !folder && session.three[at]);
            form.set_tristate(index, session.kept[at]);
        }
    }
    for (index, changed, names) in [
        (OWNER, session.owner_changed, &session.owner),
        (GROUP, session.group_changed, &session.group),
    ] {
        match (on, changed && folder) {
            (true, false) => set_list(form, index, None),
            (true, true) => {}
            (false, _) => set_list(form, index, Some(names.start(session.show_id))),
        }
    }
    if folder {
        for row in (0..3).filter(|row| !session.touched_times[*row]) {
            let time = if on { None } else { session.times[row] };
            show_time(form, session, row, time);
        }
    }
    form.set_masked_text(OCTAL, &session.octal_of(&boxes(form)));
}

/// `*` before each box, list and field that differs from the start.
pub fn marks(form: &mut Form, session: &UnixSession) {
    for at in 0..BOXES {
        let changed = form.tristate(BOX_ITEMS[at]) != session.start[at];
        set_mark(form, BOX_ITEMS[at], changed);
    }
    let octal = form.masked_text(OCTAL) != session.octal_of(&session.start);
    set_mark(form, OCTAL, octal);
    if let Some(link) = &session.link {
        let target = if session.info_turn == 0 {
            form.edit_text(INFO).to_string()
        } else {
            session.symlink.clone()
        };
        set_mark(form, INFO, target != *link);
    }
    for (index, names) in [(OWNER, &session.owner), (GROUP, &session.group)] {
        let start = &names.lines(session.show_id)[names.start(session.show_id)];
        let changed = list_text(form, index, names, session.show_id) != start;
        set_mark(form, index, changed);
    }
    let format = session.format;
    let shown = |mask: String, text: &str| MaskedInput::new(&mask, text).text();
    for (row, start) in session.times.iter().enumerate() {
        let (date, time) = super::show_time(*start, format);
        let date_changed = form.masked_text(layout::date(row)) != shown(format.date_mask(), &date);
        let time_changed =
            form.masked_text(layout::time(row)) != shown(super::time_mask(format), &time);
        set_mark(form, layout::date(row), date_changed);
        set_mark(form, layout::time(row), time_changed);
    }
}

/// Keeps the fields as they are now, to tell what the next key changes.
pub fn remember(form: &Form, session: &mut UnixSession) {
    session.seen = Seen {
        boxes: boxes(form),
        octal: form.masked_text(OCTAL),
        owner: list_state(form, OWNER),
        group: list_state(form, GROUP),
        show_id: form.is_checked(SHOW_ID),
        subfolders: form.is_checked(SUBFOLDERS),
        times: std::array::from_fn(|row| {
            (
                form.masked_text(layout::date(row)),
                form.masked_text(layout::time(row)),
            )
        }),
    };
}

/// far2l's `DN_MOUSECLICK` on a time's label: a click takes the focus to its date, a double click on
/// the access or modification line puts now into it. Returns whether the click was taken.
pub fn text_click(dialog: &mut Dialog, index: usize, double: bool) -> bool {
    let Dialog::Form {
        form,
        action: FormAction::UnixAttributes(session),
    } = dialog
    else {
        return false;
    };
    let Some(row) = (0..3).find(|row| layout::TIME_LABELS[*row] == index) else {
        return false;
    };
    if double && row < 2 {
        show_time(form, session, row, Some(SystemTime::now()));
    }
    form.focus_item(layout::date(row));
    true
}
