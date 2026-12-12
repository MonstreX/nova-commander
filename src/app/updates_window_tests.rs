//! The updater's window laid out (U8k) and the notes' markdown read, at their edges.

use super::*;
use crate::app::form::{Control, ListLine};
use crate::app::update_form::Buttons;

/// The window's items as (x, y, width) and what they are, in turn.
fn layout(form: &crate::app::form::Form) -> Vec<(u16, u16, u16, String)> {
    (form.items.iter())
        .map(|item| {
            let what = match &item.control {
                Control::Label(text) => format!("label {text}"),
                Control::ListBox(list) => format!("list {}", list.rows),
                Control::Edit(input) => format!("edit {} {}", input.text(), item.read_only),
                Control::Separator => "separator".to_string(),
                Control::Button { label, default } => format!("button {label} {default}"),
                other => format!("{other:?}"),
            };
            (item.x, item.y, item.width, what)
        })
        .collect()
}

fn shown_with(notes: &[&str], update: bool) -> Shown {
    Shown {
        head: vec!["h".to_string()],
        report: vec!["r1".to_string(), "r2".to_string()],
        notes: notes.iter().map(|line| line.to_string()).collect(),
        url: "https://e/x".to_string(),
        update,
    }
}

#[test]
fn the_window_with_update_lays_its_items_out_in_turn() {
    let (form, buttons) =
        update_form::form("Updates", &shown_with(&["n1", "a & b"], true), (100, 40));
    let row = |x: u16, y: u16, width: u16, what: &str| (x, y, width, what.to_string());
    let list_width = layout(&form)[3].2;
    assert_eq!(
        layout(&form),
        [
            row(5, 2, 0, "label h"),
            row(5, 3, 0, "label r1"),
            row(5, 4, 0, "label r2"),
            row(5, 5, list_width, "list 2"),
            row(5, 9, 0, "label Page:"),
            row(11, 9, 80, "edit https://e/x true"),
            row(0, 10, 0, "separator"),
            row(0, 11, 0, "button Update true"),
            row(0, 11, 0, "button &Open the page false"),
            row(0, 11, 0, "button Cancel false"),
        ]
    );
    assert_eq!(list_width, 86, "the text's columns");
    assert_eq!((form.width, form.height), (96, 14), "two columns each side");
    assert_eq!(
        buttons,
        Buttons {
            update: Some(7),
            open: 8,
            close: 9
        }
    );
    assert_eq!(form.focus, 7, "Update focused");
    let Control::ListBox(list) = &form.items[3].control else {
        panic!("no list");
    };
    assert_eq!(
        list.lines,
        [
            ListLine::Choice("n1".to_string()),
            ListLine::Choice("a && b".to_string())
        ],
        "a note's `&` is no hotkey"
    );
    assert!(list.no_close, "Enter in the list closes nothing");
    assert_eq!(list.list.cursor, 0);
}

#[test]
fn the_window_without_update_or_notes_closes_by_its_default_close() {
    let (form, buttons) = update_form::form("Updates", &shown_with(&[], false), (30, 20));
    let row = |x: u16, y: u16, width: u16, what: &str| (x, y, width, what.to_string());
    assert_eq!(
        layout(&form),
        [
            row(5, 2, 0, "label h"),
            row(5, 3, 0, "label r1"),
            row(5, 4, 0, "label r2"),
            row(5, 5, 0, "label Page:"),
            row(11, 5, 24, "edit https://e/x true"),
            row(0, 6, 0, "separator"),
            row(0, 7, 0, "button &Open the page false"),
            row(0, 7, 0, "button Close true"),
        ],
        "no list without notes"
    );
    assert_eq!(
        (form.width, form.height),
        (40, 10),
        "never narrower than 40"
    );
    assert_eq!(
        buttons,
        Buttons {
            update: None,
            open: 6,
            close: 7
        }
    );
    assert_eq!(form.focus, 7, "Close focused");
    assert_eq!(form.title, "Updates");
}

#[test]
fn a_short_notes_list_is_as_tall_as_its_lines() {
    let rows = |notes: &[&str]| {
        let (form, _) = update_form::form("Updates", &shown_with(notes, true), (80, 40));
        (form.items.iter())
            .find_map(|item| match &item.control {
                Control::ListBox(list) => Some(list.rows),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(rows(&["one"]), 1);
    assert_eq!(rows(&["one", "two"]), 2);
    assert_eq!(rows(&["1", "2", "3", "4", "5"]), 5);
}

#[test]
fn a_newer_release_whose_report_is_met_has_update_focused() {
    let temp = tempfile::tempdir().unwrap();
    own_program(&temp);
    let release = Release {
        version: semver::Version::new(9, 0, 0),
        notes: "- one".to_string(),
        published: None,
        package: update::release::Asset {
            name: "p.zip".to_string(),
            size: 10,
            url: "https://example.com/p.zip".to_string(),
            sha256: Some(SOME_SUM.to_string()),
        },
    };
    let mut app = App::new(temp.path(), 100, 40, &Settings::default());
    app.offer_update(release.clone(), 0);
    let focused = |app: &App| match &app.overlay {
        Some(Overlay::Dialog(Dialog::Form { form, .. })) => match &form.items[form.focus].control {
            Control::Button { label, .. } => label.clone(),
            other => panic!("{other:?}"),
        },
        _ => panic!("no window"),
    };
    assert_eq!(focused(&app), "Update");
    let (_, lines, ..) = shown(&app);
    assert!(
        !lines.iter().any(|line| line.starts_with("Released on")),
        "no day told: {lines:?}"
    );
    let mut daily = App::new(temp.path(), 100, 40, &Settings::default());
    daily.offer_update(release, 1);
    assert_eq!(focused(&daily), "Cancel", "the daily check's");
}

#[test]
fn closed_by_cancel_or_esc_nothing_starts() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = App::new(temp.path(), 100, 40, &Settings::default());
    let release = Release {
        version: semver::Version::new(9, 0, 0),
        notes: String::new(),
        published: None,
        package: update::release::Asset {
            name: "p.zip".to_string(),
            size: 10,
            url: "https://example.com/p.zip".to_string(),
            sha256: Some(SOME_SUM.to_string()),
        },
    };
    let (form, buttons) = update_form::form("Updates", &shown_with(&[], true), (100, 40));
    for button in [Some(buttons.close), None] {
        let action = (Some(Box::new(release.clone())), "u".to_string(), buttons);
        app.finish_update_form(action, &form, button);
        assert!(app.overlay.is_none(), "{button:?}");
        assert!(app.work.updated.is_none(), "{button:?}: no update started");
    }
    assert!(update_form_opened().is_empty(), "no page opened");
    let action = (None, "u".to_string(), buttons);
    app.finish_update_form(action, &form, buttons.update);
    assert!(app.work.updated.is_none(), "Update without a release");
}

#[test]
fn the_newest_without_its_day_tells_its_notes_and_its_page() {
    let this = update::this_version();
    let published = update::release::Published {
        version: this.clone(),
        date: None,
        notes: "Fixed.".to_string(),
    };
    let shown = newest_shown(Some(&published), 80);
    assert_eq!(
        shown.head,
        [format!("Nova Commander {this} is the newest version.")]
    );
    assert_eq!(shown.notes, ["Fixed."]);
    assert_eq!(
        shown.url,
        format!("https://github.com/MonstreX/nova-commander/releases/tag/v{this}")
    );
    assert!(shown.report.is_empty());
    assert!(!shown.update);
    let unlisted = newest_shown(None, 80);
    assert!(unlisted.notes.is_empty());
    assert!(!unlisted.update);
}

#[test]
fn an_ordered_lists_mark_and_a_links_text_at_their_edges() {
    assert_eq!(numbered(". x"), None, "no digits");
    assert_eq!(numbered("3."), None, "no space after");
    assert_eq!(numbered("3.x"), None);
    assert_eq!(numbered("7. "), Some(3));
    assert_eq!(numbered("text"), None);
    assert_eq!(link_texts("see [x](y"), "see [x](y", "not closed");
    assert_eq!(link_texts("[a](b) and [c](d)"), "a and c");
    assert_eq!(link_texts("x [a](b) y"), "x a y");
    assert_eq!(
        note_lines(
            "See [CHANGELOG.md](https://example.com/CHANGELOG.md) for [all](x).",
            WIDTH
        ),
        ["See CHANGELOG.md for all."],
        "markdown's links as their texts (the page's link is the window's)"
    );
}

#[test]
fn paragraphs_and_their_lines_at_their_edges() {
    assert_eq!(
        paragraphs("* item\ncontinued\n> q\n> r\n\nplain\n   indented"),
        ["* item continued", "> q", "> r", "plain indented"]
    );
    assert_eq!(paragraphs("a\n\nb"), ["a", "b"], "a blank line parts them");
    assert!(paragraphs("\n \n").is_empty());
    assert_eq!(note_lines("1. one", WIDTH), ["1. one"]);
    assert_eq!(note_lines("### `Code` **bold**", WIDTH), ["Code bold"]);
    assert_eq!(note_lines("plain", WIDTH), ["plain"]);
}

#[test]
fn a_marked_item_hangs_under_its_text() {
    let mark = hanging("\u{221A} ", &"word ".repeat(40), WIDTH);
    assert!(mark.len() > 2, "{mark:?}");
    assert!(mark[0].starts_with("\u{221A} word"));
    assert!(mark[1..].iter().all(|line| line.starts_with("  word")));
    assert!(mark.iter().all(|line| line.chars().count() <= WIDTH));
}

/// The owner's friend 2026-12-08: the notes were wrapped to the window's text and cut by their list
/// (`»` at a line's end); now to the room the list shows, on a wide screen in a wider window.
#[test]
fn the_notes_wrap_to_the_room_their_list_shows() {
    for columns in [44u16, 80, 120, 200] {
        let (text, room) = update_form::text_widths(columns);
        let notes = note_list(&format!("- {}", "word ".repeat(60)), room);
        let shown = Shown {
            notes: notes.clone(),
            ..shown_with(&[], false)
        };
        let (form, _) = update_form::form("Updates", &shown, (columns, 40));
        let list = (form.items.iter())
            .find(|item| matches!(item.control, Control::ListBox(_)))
            .unwrap();
        assert_eq!(usize::from(list.width), text, "{columns}");
        // A list shows its width less its two frames and its mark's column.
        let shows = usize::from(list.width) - 3;
        assert!(
            notes.iter().all(|line| line.chars().count() <= shows),
            "{columns}: {notes:?}"
        );
        assert!(form.width <= columns, "{columns}");
    }
    assert_eq!(
        update_form::text_widths(200),
        (90, 87),
        "100 columns at most"
    );
    assert_eq!(update_form::text_widths(80), (66, 63));
}
