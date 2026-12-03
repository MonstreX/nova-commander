//! The copy dialog's row of a server's transfer settings: the button and the plugin's line where
//! "Access rights" was, its other radio buttons gone.

use super::super::forms::transfer_form;
use super::*;
use crate::app::form::Control;

#[test]
fn the_access_rights_row_becomes_the_settings_button_and_line() {
    let mut form = transfer_form("Copy \"a\" to:", "/srv/", false);
    let settings = TransferSettings {
        summary: "Transfer type: Binary; Resume: Off".to_string(),
        ..TransferSettings::default()
    };
    show_settings(&mut form, &settings);
    let button = &form.items[SETTINGS_BUTTON];
    assert!(
        matches!(&button.control, Control::Button { label, default: false } if label.contains("&settings")),
        "{:?}",
        button.control
    );
    assert_eq!(
        (button.x, button.place),
        (5, Place::At),
        "at the row's start"
    );
    let Control::Text(line) = &form.items[SETTINGS_SUMMARY].control else {
        panic!("the line: {:?}", form.items[SETTINGS_SUMMARY].control);
    };
    assert_eq!(line, &settings.summary);
    assert!(
        form.items[SETTINGS_SUMMARY].x > button.x + 20,
        "after the button"
    );
    for index in [SECURITY_COPY, SECURITY_INHERIT] {
        assert!(form.items[index].hidden && form.items[index].disabled);
    }
    assert!(
        !form.is_checked(super::super::SECURITY_DEFAULT),
        "no right chosen"
    );
}

/// The owner (2026-12-03): a line too long for the button's row goes on rows of its own under it, the
/// dialog that much taller, everything below moved down; shown again shorter, back beside the button.
#[test]
fn a_long_line_takes_rows_of_its_own_and_gives_them_back() {
    let mut form = transfer_form("Copy", "/", false);
    let before = form.clone();
    // 82 columns: two rows of the 66 under the button.
    let long = "Transfer type: Text; Filename modification: Lower case; Set permissions: rw-r--r--";
    let settings = TransferSettings {
        summary: long.to_string(),
        ..TransferSettings::default()
    };
    show_settings(&mut form, &settings);
    assert_eq!(form.height, before.height + 2, "two rows more");
    let summary = &form.items[SETTINGS_SUMMARY];
    assert_eq!((summary.x, summary.y), (5, 6), "under the button");
    let Some(second) = form.items.last() else {
        panic!("its second row");
    };
    let (Control::Text(first), Control::Text(rest)) = (&summary.control, &second.control) else {
        panic!("two lines");
    };
    assert_eq!((second.x, second.y), (5, 7));
    assert_eq!(format!("{first} {rest}"), long, "the whole of it");
    let existing = super::super::EXISTING;
    assert_eq!(form.items[existing].y, before.items[existing].y + 2);
    let copy = super::super::COPY_BUTTON;
    assert_eq!(form.items[copy].y, before.items[copy].y + 2);

    let short = TransferSettings {
        summary: "Transfer type: Binary".to_string(),
        ..TransferSettings::default()
    };
    show_settings(&mut form, &short);
    assert_eq!(form.height, before.height);
    assert_eq!(form.items.len(), before.items.len());
    assert_eq!(form.items[SETTINGS_SUMMARY].y, 5, "beside the button again");
    assert_eq!(form.items[existing].y, before.items[existing].y);
    assert_eq!(form.items[copy].y, before.items[copy].y);
}

/// The second review: a `&` of the plugin's line (a text mask's) is shown, not taken as a hotkey -
/// beside the button and on rows of its own alike.
#[test]
fn an_ampersand_in_the_line_is_shown() {
    let mut form = transfer_form("Copy", "/", false);
    let short = TransferSettings {
        summary: "Transfer type: Automatic (a&b.txt)".to_string(),
        ..TransferSettings::default()
    };
    show_settings(&mut form, &short);
    let Control::Text(line) = &form.items[SETTINGS_SUMMARY].control else {
        panic!("a line");
    };
    assert_eq!(line, "Transfer type: Automatic (a&&b.txt)");
    let long = TransferSettings {
        summary: format!("{} x&y", "z".repeat(70)),
        ..TransferSettings::default()
    };
    show_settings(&mut form, &long);
    let Some(Control::Text(last)) = form.items.last().map(|item| &item.control) else {
        panic!("a row of its own");
    };
    // 66 columns a row: 66 of the z's, then the other four with the `&`'s word.
    assert_eq!(last, "zzzz x&&y");
}

#[test]
fn a_long_line_is_cut_inside_the_dialog() {
    let mut form = transfer_form("Copy", "/", false);
    let settings = TransferSettings {
        summary: "x".repeat(200),
        ..TransferSettings::default()
    };
    show_settings(&mut form, &settings);
    let item = &form.items[SETTINGS_SUMMARY];
    let Control::Text(line) = &item.control else {
        panic!("a line");
    };
    assert!(item.x + shown_width(line) <= WIDTH - 5, "{}", line.len());
}
