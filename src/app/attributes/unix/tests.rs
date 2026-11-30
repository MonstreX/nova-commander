//! far2l's "Attributes" dialog on made-up Unix objects (the dialog is the same on every system; what it
//! reads is Linux's): its items at far2l's places, what it starts with for one object and for a
//! selection, the rules after each key, and the request "Set" makes.

use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use super::layout::{
    self, BOX_ITEMS, GROUP, INFO, INFO_BUTTON, OCTAL, OCTAL_START, OWNER, SEPARATOR_4, SET,
    SHOW_ID, SUBFOLDERS,
};
use super::rules::{self, list_text};
use super::*;
use crate::app::dialog::{Dialog, FormAction};
use crate::app::form::{Control, Form};
use crate::platform::files::{
    Attributes, FileProperties, FileTimes, FsFlags, LinkFacts, LinkKind, UnixFacts,
};
use crate::platform::locale::DateOrder;

const DMY: TimeFormat = TimeFormat {
    order: DateOrder::DayMonthYear,
    date_separator: '.',
    time_separator: ':',
    decimal_separator: '.',
};

fn accounts() -> Accounts {
    Accounts {
        users: vec![
            (0, "root".into()),
            (1000, "ann".into()),
            (1001, "bob".into()),
        ],
        groups: vec![(0, "root".into()), (100, "users".into())],
    }
}

/// A file with `mode` (its kind of file in `kind`) owned by `uid` / `gid`.
fn object(name: &str, kind: u32, mode: u32, (uid, gid): (u32, u32)) -> Target {
    let names = accounts();
    let name_of = |list: &[(u32, String)], id: u32| {
        list.iter()
            .find(|(own, _)| *own == id)
            .map(|(_, name)| name.clone())
    };
    let directory = kind == 0o040_000;
    let at = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    Target {
        path: PathBuf::from(format!("/nowhere/{name}")),
        properties: FileProperties {
            attributes: Attributes::from_mode(kind | mode, false, directory, false),
            times: FileTimes {
                created: None,
                accessed: Some(at),
                modified: Some(at + Duration::from_secs(60)),
                changed: Some(at + Duration::from_secs(120)),
            },
            owner: name_of(&names.users, uid),
            link: None,
            names: Vec::new(),
            name_count: 1,
            unix: Some(UnixFacts {
                mode,
                uid,
                gid,
                group: name_of(&names.groups, gid),
                flags: Some(FsFlags::default()),
            }),
        },
    }
}

fn file(name: &str, mode: u32, ids: (u32, u32)) -> Target {
    object(name, 0o100_000, mode, ids)
}

fn session(targets: Vec<Target>) -> UnixSession {
    UnixSession::with_accounts(targets, "a.txt".to_string(), None, DMY, &accounts())
}

/// The dialog as it opens, its marks and what it remembers set.
fn opened(targets: Vec<Target>) -> Dialog {
    let mut session = session(targets);
    let mut form = layout::main_form(&session);
    rules::marks(&mut form, &session);
    rules::remember(&form, &mut session);
    Dialog::Form {
        form,
        action: FormAction::UnixAttributes(Box::new(session)),
    }
}

fn parts(dialog: &mut Dialog) -> (&mut Form, &mut UnixSession) {
    match dialog {
        Dialog::Form {
            form,
            action: FormAction::UnixAttributes(session),
        } => (form, session),
        _ => panic!("no far2l dialog"),
    }
}

fn text_of(form: &Form, index: usize) -> &str {
    match form.control(index) {
        Some(Control::Text(text) | Control::Label(text) | Control::Button { label: text, .. }) => {
            text
        }
        other => panic!("{other:?}"),
    }
}

fn states(form: &Form) -> Vec<Option<bool>> {
    BOX_ITEMS
        .iter()
        .map(|index| form.tristate(*index))
        .collect()
}

#[test]
fn the_boxes_have_far2l_s_labels() {
    let mut dialog = opened(vec![file("a.txt", 0o644, (1000, 100))]);
    let (form, _) = parts(&mut dialog);
    let labels: Vec<&str> = (BOX_ITEMS.iter())
        .map(|index| match form.control(*index) {
            Some(Control::Tristate { label, .. }) => label.as_str(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        labels,
        [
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
            "&Append"
        ]
    );
    assert!(matches!(form.control(SHOW_ID), Some(Control::Check { .. })));
    assert_eq!(text_of(form, INFO_BUTTON), "&Info:");
    assert_eq!(
        text_of(form, layout::TIME_LABELS[1]),
        "Last modification &time"
    );
    assert_eq!(text_of(form, SET), "Set");
}

#[test]
fn the_items_stand_at_far2l_s_places() {
    let mut dialog = opened(vec![file("a.txt", 0o644, (1000, 100))]);
    let (form, _) = parts(&mut dialog);
    assert_eq!((form.width, form.height), (70, 26));
    let at = |index: usize| (form.items[index].x, form.items[index].y);
    assert_eq!(
        (at(INFO), at(OWNER), at(GROUP)),
        ((19, 5), (19, 7), (19, 8))
    );
    assert_eq!(
        (at(BOX_ITEMS[0]), at(BOX_ITEMS[8]), at(BOX_ITEMS[11])),
        ((19, 11), (33, 13), (41, 13))
    );
    assert_eq!((at(BOX_ITEMS[12]), at(BOX_ITEMS[13])), ((6, 15), (28, 15)));
    assert_eq!((at(OCTAL), text_of(form, OCTAL_START)), ((60, 12), "0644"));
    assert_eq!(form.masked_text(OCTAL), "0644");
    assert_eq!(at(layout::date(0)), (41, 18));
    assert!(
        form.items[layout::date(2)].read_only,
        "the status change is the system's"
    );
    assert!(form.items[SEPARATOR_4].hidden && form.items[SUBFOLDERS].hidden);
    assert_eq!(at(SET).1, 23);
}

#[test]
fn one_file_starts_with_its_mode_owner_group_and_times() {
    let mut dialog = opened(vec![file("a.txt", 0o4751, (1000, 100))]);
    let (form, session) = parts(&mut dialog);
    assert_eq!(
        states(form),
        [
            true, true, true, true, false, true, false, false, true, true, false, false, false,
            false
        ]
        .map(Some)
    );
    assert_eq!(session.three, [false; BOXES], "one object: two states");
    assert_eq!(form.masked_text(OCTAL), "4751");
    assert_eq!(list_text(form, OWNER, &session.owner, false), "ann");
    assert_eq!(list_text(form, GROUP, &session.group, false), "users");
    let (date, time) = show_time(session.times[0], DMY);
    assert_eq!(time.chars().count(), 12, "to the millisecond");
    assert_eq!(form.masked_text(layout::time(0)), time);
    assert_eq!(
        form.masked_text(layout::date(0)).trim_end(),
        date.trim_end()
    );
    assert!(
        (0..BOXES).all(|at| text_of(form, BOX_ITEMS[at] - 1).is_empty()),
        "no marks"
    );
}

#[test]
fn a_box_rewrites_the_octal_and_an_octal_typed_sets_the_boxes() {
    let mut dialog = opened(vec![file("a.txt", 0o644, (1000, 100))]);
    let (form, _) = parts(&mut dialog);
    form.set_tristate(BOX_ITEMS[2], Some(true));
    rules::follow(&mut dialog);
    let (form, session) = parts(&mut dialog);
    assert_eq!(form.masked_text(OCTAL), "0744");
    assert_eq!(text_of(form, BOX_ITEMS[2] - 1), "*");
    assert_eq!(text_of(form, OCTAL - 1), "*");
    assert!(session.touched[2]);

    form.set_masked_text(OCTAL, "2750");
    rules::follow(&mut dialog);
    let (form, _) = parts(&mut dialog);
    assert_eq!(
        states(form),
        [
            true, true, true, true, false, true, false, false, false, false, true, false, false,
            false
        ]
        .map(Some)
    );
    form.set_masked_text(OCTAL, "07-5");
    rules::follow(&mut dialog);
    let (form, _) = parts(&mut dialog);
    assert_eq!(
        states(form)[3..6],
        [None, None, None],
        "a `-` leaves its three"
    );
}

#[test]
fn a_selection_shows_what_differs_as_unknown_and_counts_its_kinds() {
    let targets = vec![
        file("a", 0o644, (1000, 100)),
        file("b", 0o600, (1001, 100)),
        object("d", 0o040_000, 0o755, (1000, 100)),
    ];
    let mut dialog = opened(targets);
    let (form, session) = parts(&mut dialog);
    assert_eq!(states(form)[0], Some(true), "all have the user's read");
    assert_eq!(states(form)[3], None, "some have the group's read");
    assert!(
        session.three.iter().all(|three| *three),
        "a folder among them: three states"
    );
    assert_eq!(
        list_text(form, OWNER, &session.owner, false),
        "(multiple values)"
    );
    assert_eq!(list_text(form, GROUP, &session.group, false), "users");
    assert_eq!(
        session.group.names[0], "(multiple values)",
        "offered for a selection"
    );
    assert_eq!(form.edit_text(INFO), "selected 3 items (dirs: 1, files: 2)");
    assert!(!form.items[SUBFOLDERS].hidden);
    assert_eq!(
        form.height, 30,
        "two rows for the subfolders, two for the note"
    );
}

#[test]
fn show_id_lists_numbers_with_names_back_at_the_start() {
    let mut dialog = opened(vec![file("a.txt", 0o644, (1000, 100))]);
    let (form, _) = parts(&mut dialog);
    if let Some(Control::Check { checked, .. }) = form.control_mut(SHOW_ID) {
        *checked = true;
    }
    rules::follow(&mut dialog);
    let (form, session) = parts(&mut dialog);
    assert_eq!(list_text(form, OWNER, &session.owner, true), "  1000: ann");
    assert_eq!(
        list_text(form, GROUP, &session.group, true),
        "   100: users"
    );
    assert_eq!(Names::name_of("  1000: ann"), Some("ann"));
    assert_eq!(Names::name_of("(multiple values)"), None);
}

#[test]
fn set_gives_the_bits_checked_and_cleared_and_only_what_changed() {
    let mut dialog = opened(vec![file("a.txt", 0o644, (1000, 100))]);
    let (form, session) = parts(&mut dialog);
    let untouched = apply::request(session, form);
    let unix = untouched.unix.clone().unwrap();
    assert_eq!((unix.set_mode, unix.clear_mode), (0o644, 0o7777 & !0o644));
    assert_eq!((untouched.owner.as_str(), unix.group.as_str()), ("", ""));
    assert_eq!((unix.immutable, unix.append), (Some(false), Some(false)));
    assert!(
        untouched.times.iter().all(|edit| edit.date.is_empty()),
        "no line given a time"
    );

    let bob = session
        .owner
        .names
        .iter()
        .position(|name| name == "bob")
        .unwrap();
    if let Some(Control::DropDown { chosen, .. }) = form.control_mut(OWNER) {
        *chosen = bob;
    }
    form.set_masked_text(layout::date(1), "01.02.2020");
    rules::follow(&mut dialog);
    let (form, session) = parts(&mut dialog);
    assert_eq!(text_of(form, OWNER - 1), "*");
    let request = apply::request(session, form);
    assert_eq!(request.owner, "bob");
    assert_eq!(
        request.times[0].date.trim_end(),
        "01.02.2020",
        "the modification is FAR's write line"
    );
    assert!(
        request.times[2].date.is_empty(),
        "the access line was not given a time"
    );
}

#[test]
fn subfolders_turn_a_folder_s_boxes_unknown_and_blank_its_lists_and_back() {
    let mut dialog = opened(vec![object("d", 0o040_000, 0o755, (1000, 100))]);
    let (form, _) = parts(&mut dialog);
    form.set_tristate(BOX_ITEMS[1], Some(false));
    rules::follow(&mut dialog);
    let (form, _) = parts(&mut dialog);
    if let Some(Control::Check { checked, .. }) = form.control_mut(SUBFOLDERS) {
        *checked = true;
    }
    rules::follow(&mut dialog);
    let (form, session) = parts(&mut dialog);
    assert_eq!(states(form)[0], None, "not changed by hand");
    assert_eq!(states(form)[1], Some(false), "changed by hand: kept");
    assert_eq!(list_text(form, OWNER, &session.owner, false), "");
    assert_eq!(
        form.masked_text(layout::date(0)).trim_matches([' ', '.']),
        ""
    );
    let request = apply::request(session, form);
    assert_eq!(request.owner, "", "a blank list leaves the owner");
    let unix = request.unix.unwrap();
    assert_eq!(
        (unix.set_mode, unix.clear_mode),
        (0, 0o200),
        "only what is not `[?]`"
    );

    if let Some(Control::Check { checked, .. }) = form.control_mut(SUBFOLDERS) {
        *checked = false;
    }
    rules::follow(&mut dialog);
    let (form, session) = parts(&mut dialog);
    assert_eq!(states(form)[0], Some(true));
    assert_eq!(states(form)[1], Some(false));
    assert_eq!(list_text(form, OWNER, &session.owner, false), "ann");
}

#[test]
fn originals_put_the_boxes_and_lists_back() {
    let mut dialog = opened(vec![file("a.txt", 0o644, (1000, 100))]);
    let (form, session) = parts(&mut dialog);
    form.set_masked_text(OCTAL, "0000");
    if let Some(Control::DropDown { chosen, .. }) = form.control_mut(GROUP) {
        *chosen = 0;
    }
    let _ = session;
    rules::follow(&mut dialog);
    let (form, session) = parts(&mut dialog);
    rules::mode_original(form, session);
    rules::owner_original(form, session);
    assert_eq!(form.masked_text(OCTAL), "0644");
    assert_eq!(list_text(form, GROUP, &session.group, false), "users");
    assert!((0..BOXES).all(|at| text_of(form, BOX_ITEMS[at] - 1).is_empty()));
}

#[test]
fn a_link_edits_its_target_and_changes_it_only_when_it_differs() {
    let mut link = file("l", 0o777, (1000, 100));
    link.properties.attributes = Attributes::from_mode(0o120_777, false, false, false);
    link.properties.link = Some(LinkFacts {
        kind: LinkKind::Symlink,
        target: "target.txt".to_string(),
        volume: false,
        known: true,
        editable: true,
    });
    let mut dialog = opened(vec![link]);
    let (form, session) = parts(&mut dialog);
    assert_eq!(text_of(form, INFO_BUTTON), "S&ymlink:");
    let button = &form.items[INFO_BUTTON];
    assert_eq!(
        (button.x, button.place),
        (5, crate::app::form::Place::At),
        "at its own column, left of the target"
    );
    assert_eq!(form.edit_text(INFO), "target.txt");
    assert!(!form.items[INFO].read_only);
    let note = SET - 2;
    assert!(!form.items[note].hidden, "the note on links shows");
    assert_eq!(apply::request(session, form).link_target, None);
    form.set_edit_text(INFO, "other.txt");
    rules::follow(&mut dialog);
    let (form, session) = parts(&mut dialog);
    assert_eq!(text_of(form, INFO - 1), "*");
    assert_eq!(
        apply::request(session, form).link_target.as_deref(),
        Some("other.txt")
    );
}

/// far2l's `SymLinkInfoCycle` with what was looked up off the screen's thread (review of the Linux
/// implementation B10): the object, its kind, the target again, editable only then.
#[test]
fn a_link_s_button_shows_what_was_looked_up_then_its_target_again() {
    let mut link = file("l", 0o777, (1000, 100));
    link.properties.attributes = Attributes::from_mode(0o120_777, false, false, false);
    link.properties.link = Some(LinkFacts {
        kind: LinkKind::Symlink,
        target: "target.txt".to_string(),
        volume: false,
        known: true,
        editable: true,
    });
    let mut dialog = opened(vec![link]);
    let (form, session) = parts(&mut dialog);
    apply::show_info(form, session, Some("/real/target.txt".to_string()));
    assert_eq!(form.edit_text(INFO), "/real/target.txt");
    assert!(form.items[INFO].read_only);
    apply::show_info(form, session, Some("ASCII text".to_string()));
    assert_eq!(form.edit_text(INFO), "ASCII text");
    apply::show_info(form, session, None);
    assert_eq!(form.edit_text(INFO), "target.txt", "the target as it was");
    assert!(!form.items[INFO].read_only);
}

#[test]
fn a_time_to_the_millisecond_is_read_as_ticks_and_a_blank_fraction_stays_blank() {
    assert_eq!(ticks_field("12:34:56.789"), "12:34:56.7890000");
    assert_eq!(ticks_field("12:34:56.   "), "12:34:56.       ");
    assert_eq!(time_mask(DMY), "99:99:99.999");
}
