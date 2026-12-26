//! A target that names nothing, as FAR's copy.cpp takes it (U18): an empty line or `.` copies nothing and
//! asks nothing (`copy_selected_items`: `Dest.empty() || IsCurrentDirectory(Dest)`); a list of
//! destinations with no name in it says "Incorrect target list" and the dialog stays
//! (`MCopyIncorrectTargetList`).

use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use super::App;
use super::Overlay;
use super::dialog::{Dialog, FormAction};
use super::transfer_mask_tests::{app_on, names, press, shown, type_and_go};

fn one_file() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("a.txt"), "a").unwrap();
    let mut app = app_on(temp.path(), 2);
    app.panels[0].go_to_name("a.txt");
    (temp, app)
}

#[test]
fn an_empty_target_copies_nothing_and_asks_nothing() {
    for typed in ["", ".", &format!(".{}", std::path::MAIN_SEPARATOR)] {
        let (temp, mut app) = one_file();
        type_and_go(&mut app, KeyCode::F(5), KeyModifiers::NONE, typed);
        assert_eq!(shown(&app), None, "typed {typed:?}");
        assert_eq!(names(temp.path()), ["a.txt"], "typed {typed:?}");
        assert!(app.tasks.is_empty(), "typed {typed:?}");
    }
}

/// The review of U18: "Process multiple destinations" ticked and nothing typed is one empty destination
/// in FAR (no `,` or `;` to split at): nothing copied, nothing asked.
#[test]
fn several_destinations_ticked_with_nothing_typed_copy_nothing_and_ask_nothing() {
    let (temp, mut app) = one_file();
    press(&mut app, KeyCode::F(5), KeyModifiers::NONE);
    let Some(Overlay::Dialog(Dialog::Form { form, .. })) = &mut app.overlay else {
        panic!("no copy dialog");
    };
    form.set_edit_text(super::transfer_dialog::TARGET, "  ");
    form.set_checked(super::transfer_dialog::MULTIPLE_TARGETS, true);
    form.focus_item(super::transfer_dialog::COPY_BUTTON);
    press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(shown(&app), None, "no \"Incorrect target list\"");
    assert_eq!(names(temp.path()), ["a.txt"]);
    assert!(app.tasks.is_empty());
}

#[test]
fn a_list_of_destinations_with_no_name_says_so_and_the_dialog_stays() {
    let (temp, mut app) = one_file();
    type_and_go(&mut app, KeyCode::F(5), KeyModifiers::NONE, " ; ,;");
    let Some(Overlay::Dialog(Dialog::Confirm { lines, .. })) = &app.overlay else {
        panic!("no warning: {:?}", shown(&app));
    };
    assert_eq!(lines, &["Incorrect target list"]);
    press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(
        matches!(
            app.overlay,
            Some(Overlay::Dialog(Dialog::Form {
                action: FormAction::Transfer { .. },
                ..
            }))
        ),
        "the copy dialog back"
    );
    assert_eq!(names(temp.path()), ["a.txt"]);
}
