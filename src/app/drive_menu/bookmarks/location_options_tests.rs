use super::*;
use crate::app::Overlay;
use crate::app::Side;
use crate::app::dialog::DialogOutcome;
use crate::app::fileops::tests::{app_in, submit_dialog};

fn shown(app: &mut App) -> &mut Form {
    match &mut app.overlay {
        Some(Overlay::Dialog(Dialog::Form {
            form,
            action: FormAction::LocationOptions(_),
        })) => form,
        _ => panic!("no options dialog"),
    }
}

const PLACE: MenuPlace = MenuPlace {
    side: Side::Left,
    selected: 0,
};

/// far2l's dialog: its title, the program's values, the edits disabled with the mounts off.
#[test]
fn the_dialog_shows_far2l_s_options_as_they_are() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.config.location_menu.show_mounts = false;
    app.ask_location_options(PLACE);
    let form = shown(&mut app);
    assert_eq!(form.title, "Location Menu Options");
    assert!(!form.is_checked(MOUNTS));
    assert_eq!(form.edit_text(COLUMN2), "$U$</$>$T");
    assert_eq!(form.edit_text(COLUMN3), "$S$D");
    assert!(form.edit_text(EXCEPTIONS).starts_with("/System*;/proc"));
    assert!(
        [EXCEPTIONS, COLUMN2, COLUMN3]
            .iter()
            .all(|&at| form.items[at].disabled)
    );
    assert!(form.is_checked(BOOKMARKS));
}

/// OK keeps what was changed and the menu comes back; Cancel keeps nothing.
#[test]
fn ok_keeps_the_choices_and_cancel_does_not() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let plugins = app.config.drive_columns.plugins;
    app.ask_location_options(PLACE);
    let form = shown(&mut app);
    form.set_edit_text(COLUMN2, "$F free");
    form.set_edit_text(EXCEPTIONS, "/boot*");
    submit_dialog(&mut app, DialogOutcome::Cancel);
    assert_eq!(app.config.location_menu.column2, "$U$</$>$T");
    app.overlay = None;

    app.ask_location_options(PLACE);
    let form = shown(&mut app);
    form.set_edit_text(COLUMN2, "$F free");
    form.set_edit_text(COLUMN3, "$N");
    form.set_edit_text(EXCEPTIONS, "/boot*");
    for at in [BOOKMARKS, PLUGINS] {
        if let Control::Check { checked, .. } = &mut form.items[at].control {
            *checked = !*checked;
        }
    }
    submit_dialog(&mut app, DialogOutcome::Button(OK));
    let options = &app.config.location_menu;
    assert_eq!(
        (
            options.column2.as_str(),
            options.column3.as_str(),
            options.exceptions.as_str()
        ),
        ("$F free", "$N", "/boot*")
    );
    assert!(!options.show_bookmarks);
    assert_eq!(app.config.drive_columns.plugins, !plugins);
    assert!(
        matches!(
            app.overlay,
            Some(Overlay::DriveMenu(_)) | Some(Overlay::Dialog(_))
        ),
        "the menu comes back"
    );
}

/// F9 in Linux's location menu: far2l's dialog, not FAR's columns.
#[cfg(target_os = "linux")]
#[test]
fn f9_in_the_location_menu_opens_far2l_s_dialog() {
    use ratatui::crossterm::event::{KeyCode, KeyEvent};
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.open_drive_menu(Side::Left);
    crate::app::waiting::finish_waiting(&mut app);
    let Some(Overlay::DriveMenu(opened)) = app.overlay.take() else {
        panic!("the location menu");
    };
    app.handle_drive_menu_key(opened, KeyEvent::from(KeyCode::F(9)));
    assert_eq!(shown(&mut app).title, "Location Menu Options");
}
