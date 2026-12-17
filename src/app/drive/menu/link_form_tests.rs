//! The link's dialog: a new one for the panel's folder, what each kind lets be filled in, what is
//! refused, what OK keeps and where.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::dialog::DialogOutcome;
use crate::app::drive::location_keys::tests::{places, press};
use crate::app::fileops::tests::{app_in, submit_dialog};
use crate::app::{Overlay, Side};

fn menu_app() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.show_drive_menu(Side::Right, places(), 0);
    (temp, app)
}

fn form(app: &mut App) -> &mut Form {
    let Some(Overlay::Dialog(Dialog::Form {
        form,
        action: FormAction::DriveLink(_),
    })) = &mut app.overlay
    else {
        panic!("the link's dialog");
    };
    form
}

fn choose(app: &mut App, list: usize, line: usize) {
    if let Some(Control::DropDown { chosen, .. }) = form(app).control_mut(list) {
        *chosen = line;
    }
    let Some(Overlay::Dialog(mut dialog)) = app.overlay.take() else {
        panic!("a dialog");
    };
    follow(&mut dialog);
    app.overlay = Some(Overlay::Dialog(dialog));
}

#[test]
fn ctrl_l_on_a_drive_makes_a_link_to_the_panels_folder() {
    let (temp, mut app) = menu_app();
    press(&mut app, KeyCode::Char('l'), KeyModifiers::CONTROL);
    let shown = form(&mut app);
    assert_eq!(shown.title, "New link");
    assert_eq!(shown.edit_text(TARGET), temp.path().to_str().unwrap());
    assert!(shown.items[SPECIAL].disabled && !shown.items[TARGET].disabled);
    shown.set_edit_text(NAME, " Work ");
    shown.set_masked_text(KEY, "w");
    submit_dialog(&mut app, DialogOutcome::Button(OK));
    let links = &app.config.location_menu.links;
    assert_eq!(links.len(), 1);
    assert_eq!((links[0].name.as_str(), &*links[0].hotkey), ("Work", "w"));
    assert_eq!(links[0].kind, "folder");
    let Some(Overlay::DriveMenu(menu)) = &app.overlay else {
        panic!("the menu back");
    };
    assert_eq!(menu.link_at(menu.selected), Some(0), "the cursor on it");
}

#[test]
fn cancel_makes_none_and_brings_the_menu_back() {
    let (_temp, mut app) = menu_app();
    press(&mut app, KeyCode::Char('l'), KeyModifiers::CONTROL);
    submit_dialog(&mut app, DialogOutcome::Cancel);
    assert!(app.config.location_menu.links.is_empty());
    assert!(matches!(app.overlay, Some(Overlay::DriveMenu(_))));
}

#[test]
fn each_kind_takes_its_own_and_ins_puts_the_next_after() {
    let (_temp, mut app) = menu_app();
    press(&mut app, KeyCode::Char('l'), KeyModifiers::CONTROL);
    choose(&mut app, KIND, 1);
    let shown = form(&mut app);
    assert!(!shown.items[SPECIAL].disabled && shown.items[TARGET].disabled);
    let downloads = specials(&DriveLink::default())
        .iter()
        .position(|id| *id == "downloads");
    choose(&mut app, SPECIAL, downloads.unwrap());
    submit_dialog(&mut app, DialogOutcome::Button(OK));
    press(&mut app, KeyCode::Insert, KeyModifiers::NONE);
    choose(&mut app, KIND, 2);
    let shown = form(&mut app);
    assert!(
        matches!(&shown.items[TARGET_LABEL].control, Control::Text(text) if text.contains("prefix:"))
    );
    shown.set_edit_text(TARGET, "tmp:+list.temp");
    submit_dialog(&mut app, DialogOutcome::Button(OK));
    let links = &app.config.location_menu.links;
    let kept: Vec<(&str, &str)> = (links.iter())
        .map(|link| (link.kind.as_str(), link.target.as_str()))
        .collect();
    assert_eq!(
        kept,
        [("special", "downloads"), ("command", "tmp:+list.temp")]
    );
}

#[test]
fn what_goes_nowhere_is_refused_with_the_dialog_back_as_it_was() {
    let (_temp, mut app) = menu_app();
    press(&mut app, KeyCode::Char('l'), KeyModifiers::CONTROL);
    form(&mut app).set_edit_text(NAME, "Kept");
    form(&mut app).set_edit_text(TARGET, "  ");
    submit_dialog(&mut app, DialogOutcome::Button(OK));
    assert!(matches!(
        app.overlay,
        Some(Overlay::Dialog(Dialog::Confirm { .. }))
    ));
    submit_dialog(&mut app, DialogOutcome::Button(0));
    assert_eq!(form(&mut app).edit_text(NAME), "Kept");
    assert!(app.config.location_menu.links.is_empty());
    assert!(refusal(LinkKind::Command, "no prefix").is_some());
    assert!(refusal(LinkKind::Command, "tmp:").is_none());
    assert!(refusal(LinkKind::Registry, r"HKCU\Value").is_some());
    assert!(refusal(LinkKind::Registry, r"HKCU\Key\Value").is_none());
    assert!(refusal(LinkKind::Menu, "").is_none());
}

#[test]
fn f4_changes_a_submenus_name_and_keeps_its_links() {
    let (_temp, mut app) = menu_app();
    let inside = DriveLink {
        kind: "folder".to_string(),
        target: "x".to_string(),
        ..DriveLink::default()
    };
    app.config.location_menu.links = vec![DriveLink {
        name: "Old".to_string(),
        kind: "menu".to_string(),
        links: vec![inside.clone()],
        ..DriveLink::default()
    }];
    let links_at = places().len() + 1;
    app.show_drive_menu(Side::Right, places(), links_at);
    press(&mut app, KeyCode::F(4), KeyModifiers::NONE);
    let shown = form(&mut app);
    assert_eq!(shown.title, "Change the link");
    assert!(shown.items[SPECIAL].disabled && shown.items[TARGET].disabled);
    shown.set_edit_text(NAME, "New");
    submit_dialog(&mut app, DialogOutcome::Button(OK));
    let links = &app.config.location_menu.links;
    assert_eq!((links.len(), links[0].name.as_str()), (1, "New"));
    assert_eq!(links[0].links, [inside]);
}

#[test]
fn the_kind_chosen_by_key_frees_its_field() {
    let (_temp, mut app) = menu_app();
    press(&mut app, KeyCode::Char('l'), KeyModifiers::CONTROL);
    form(&mut app).focus = KIND;
    app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::ALT));
    for key in [KeyCode::Down, KeyCode::Enter] {
        app.handle_key(KeyEvent::new(key, KeyModifiers::NONE));
    }
    let shown = form(&mut app);
    assert_eq!(shown.chosen(KIND), 1, "the special folder");
    assert!(!shown.items[SPECIAL].disabled && shown.items[TARGET].disabled);
}

#[test]
fn another_systems_folder_and_a_later_versions_kind_are_kept() {
    let mut link = DriveLink {
        kind: "special".to_string(),
        target: "someday".to_string(),
        ..DriveLink::default()
    };
    let (_, same) = written(&link_form(&link, false), &link);
    assert_eq!(same, link);
    link.kind = "cloud".to_string();
    let (kind, same) = written(&link_form(&link, false), &link);
    assert_eq!((kind, same), (LinkKind::Folder, link));
}

#[test]
fn every_special_folder_offered_has_a_name() {
    for id in specials(&DriveLink::default()) {
        assert!(SPECIAL_NAMES.iter().any(|(known, _)| *known == id), "{id}");
    }
}
