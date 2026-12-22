//! A disk's folder that cannot be entered: what is wrong with its path, the nearest folder, the dialog
//! and its buttons (FAR's on Windows, far2l's on Linux).

use super::*;
use crate::app::Overlay;
use crate::app::dialog::DialogOutcome;
use crate::app::fileops::tests::{app_in, submit_dialog};
use crate::app::waiting::finish_waiting;
use crate::platform::files::{NewLink, make_link};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// `link` made to lead to `gone`, which is then taken away.
fn broken_link(temp: &Path) -> (PathBuf, PathBuf) {
    let (link, gone) = (temp.join("link"), temp.join("gone"));
    std::fs::create_dir(&gone).unwrap();
    make_link(NewLink::Junction, &gone, &link).unwrap();
    std::fs::remove_dir(&gone).unwrap();
    (link, gone)
}

#[test]
fn the_first_part_of_the_path_not_there_is_told() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("a")).unwrap();
    let folder = temp.path().join("a").join("b").join("c");
    assert_eq!(
        what_is_wrong(&folder),
        Wrong::Gone(temp.path().join("a").join("b"))
    );
    assert_eq!(what_is_wrong(&temp.path().join("a")), Wrong::Nothing);
}

/// The test's own junction refusing what Windows' profile links refuse (Everyone denied "synchronize" and
/// "list folder" on the link itself, `icacls /L`) while the guard lives.
#[cfg(windows)]
struct Refusing<'a>(&'a Path);

#[cfg(windows)]
impl<'a> Refusing<'a> {
    fn new(link: &'a Path) -> Self {
        Self::icacls(link, &["/deny", "*S-1-1-0:(S,RD)"]);
        Self(link)
    }

    fn icacls(link: &Path, arguments: &[&str]) {
        let done = std::process::Command::new("icacls")
            .arg(link)
            .args(arguments)
            .arg("/L")
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    }
}

#[cfg(windows)]
impl Drop for Refusing<'_> {
    fn drop(&mut self) {
        Self::icacls(self.0, &["/remove:d", "*S-1-1-0"]);
    }
}

/// The friend's "Главное меню": the link opens nothing, its place is there - never a place gone; where it
/// leads when the link tells that (the friend's status line showed it; the same rights here refuse even
/// reading the link).
#[cfg(windows)]
#[test]
fn a_link_that_refuses_to_be_opened_is_no_place_gone() {
    let temp = tempfile::tempdir().unwrap();
    let (target, link) = (temp.path().join("target"), temp.path().join("refusing"));
    std::fs::create_dir(&target).unwrap();
    make_link(NewLink::Junction, &target, &link).unwrap();
    let _refusing = Refusing::new(&link);
    let error = std::fs::read_dir(&link).map(|_| ()).unwrap_err();
    assert_eq!(
        error.kind(),
        io::ErrorKind::PermissionDenied,
        "as Windows' own"
    );
    let told = match crate::platform::files::link_target(&link) {
        Ok(_) => Wrong::Link(target),
        Err(_) => Wrong::Nothing,
    };
    assert_eq!(what_is_wrong(&link), told);
    assert!(wrong_lines(&link, &Wrong::Nothing).is_empty());
}

#[test]
fn a_link_whose_place_is_gone_is_told_with_its_place() {
    let temp = tempfile::tempdir().unwrap();
    let (link, gone) = broken_link(temp.path());
    let broken = Wrong::BrokenLink {
        link: link.clone(),
        target: gone.clone(),
    };
    assert_eq!(what_is_wrong(&link), broken);
    assert_eq!(what_is_wrong(&link.join("sub")), broken, "on the way too");
    std::fs::create_dir(&gone).unwrap();
    assert_eq!(what_is_wrong(&link), Wrong::Link(gone), "a link that works");
}

#[test]
fn a_relative_link_is_told_from_its_folder() {
    let temp = tempfile::tempdir().unwrap();
    let link = temp.path().join("rel");
    // Unix's links (a relative symbolic link needs rights Windows gives only to some; its junctions are
    // absolute).
    if !crate::platform::files::WINDOWS_LINK_KINDS {
        make_link(NewLink::Symbolic, Path::new("away"), &link).unwrap();
        assert_eq!(
            what_is_wrong(&link),
            Wrong::BrokenLink {
                link: link.clone(),
                target: temp.path().join("away"),
            }
        );
    }
}

#[test]
fn the_nearest_folder_is_the_first_one_above_that_is_there() {
    let temp = tempfile::tempdir().unwrap();
    let (link, _) = broken_link(temp.path());
    assert_eq!(
        nearest_folder(&link.join("sub")),
        Some((temp.path().to_path_buf(), Some("link".to_string())))
    );
    let deep = temp.path().join("x").join("y");
    assert_eq!(
        nearest_folder(&deep),
        Some((temp.path().to_path_buf(), Some("x".to_string())))
    );
}

#[test]
fn only_a_disks_folder_carries_its_path_and_the_text_stays_the_systems() {
    let error = || io::Error::new(io::ErrorKind::NotFound, "not there");
    let disk = cannot_enter(&VfsPath::local("C:/x"), error());
    assert_eq!(disk.kind(), io::ErrorKind::NotFound);
    assert_eq!(disk.to_string(), "not there");
    assert!(
        disk.get_ref()
            .unwrap()
            .downcast_ref::<CannotEnter>()
            .is_some()
    );
    let plugin = cannot_enter(&VfsPath::parse("nosuch://host/x"), error());
    assert!(
        plugin
            .get_ref()
            .unwrap()
            .downcast_ref::<CannotEnter>()
            .is_none()
    );
    let stopped = io::Error::from(io::ErrorKind::Interrupted);
    let stopped = cannot_enter(&VfsPath::local("C:/x"), stopped);
    assert!(stopped.get_ref().is_none(), "Esc's stop stays as it was");
}

fn the_form(app: &App) -> (&Form, &FormAction) {
    match &app.overlay {
        Some(Overlay::Dialog(Dialog::Form { form, action })) => (form, action),
        _ => panic!("no dialog"),
    }
}

fn texts(form: &Form) -> Vec<String> {
    (form.items.iter())
        .filter_map(|item| match &item.control {
            Control::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn button(form: &Form, label: &str) -> usize {
    (form.items.iter())
        .position(
            |item| matches!(&item.control, Control::Button { label: own, .. } if own == label),
        )
        .unwrap_or_else(|| panic!("no {label}"))
}

/// The broken link entered: FAR's (far2l's) dialog naming the link and where it leads. Enter on it
/// where it is a folder (a junction keeps the folder attribute); a Unix link with nothing behind it is a
/// file in the panel (far2l's too), so its folder is gone to as `cd` goes.
fn enter_broken_link() -> (tempfile::TempDir, App, PathBuf, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("folder")).unwrap();
    let (link, gone) = broken_link(temp.path());
    let mut app = app_in(temp.path());
    let at = (app.panels[0].entries.iter())
        .position(|entry| entry.name == "link")
        .unwrap();
    app.panels[0].cursor = at;
    if app.panels[0].entries[at].is_dir {
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    } else {
        let error = app.panels[0].change_dir(&VfsPath::local(&link), None);
        app.show_error("Change directory", &error.unwrap_err());
    }
    finish_waiting(&mut app);
    (temp, app, link, gone)
}

#[test]
fn enter_on_a_broken_link_names_it_says_where_it_leads_and_asks() {
    let (temp, app, link, gone) = enter_broken_link();
    let (form, _) = the_form(&app);
    assert!(form.warning, "FAR's warning colours");
    assert_eq!(form.title, "Error");
    let lines = texts(form);
    assert_eq!(lines[0], link.display().to_string(), "the folder first");
    assert_eq!(lines[1], "The link leads to a folder that does not exist:");
    assert_eq!(lines[2], gone.display().to_string());
    let told = if platform::files::NEAREST_FOLDER_QUESTION {
        assert_eq!(lines[3], "Jump to the nearest existing folder?");
        button(form, "&Yes");
        button(form, "&No");
        4
    } else {
        button(form, "Ignore");
        button(form, "&Retry");
        3
    };
    assert!(lines.len() > told, "the system's text after them");
    assert_eq!(app.panels[0].path.as_local(), Some(temp.path()));
}

#[test]
fn the_first_button_goes_to_the_nearest_folder_or_tries_again() {
    let (temp, mut app, _, gone) = enter_broken_link();
    let (form, _) = the_form(&app);
    if platform::files::NEAREST_FOLDER_QUESTION {
        let yes = button(form, "&Yes");
        submit_dialog(&mut app, DialogOutcome::Button(yes));
        assert!(app.overlay.is_none());
        assert_eq!(app.panels[0].path.as_local(), Some(temp.path()));
        let current = app.panels[0].current().unwrap();
        assert_eq!(current.name, "link", "the cursor on the link");
    } else {
        // far2l's Retry: the place there now, the link goes in.
        std::fs::create_dir(&gone).unwrap();
        let retry = button(form, "&Retry");
        submit_dialog(&mut app, DialogOutcome::Button(retry));
        finish_waiting(&mut app);
        assert_eq!(
            app.panels[0].path.as_local(),
            Some(temp.path().join("link").as_path())
        );
    }
}

#[test]
fn no_and_ignore_leave_the_panel_where_it_is() {
    let (temp, mut app, _, _) = enter_broken_link();
    let (form, _) = the_form(&app);
    let label = match platform::files::NEAREST_FOLDER_QUESTION {
        true => "&No",
        false => "Ignore",
    };
    let at = button(form, label);
    submit_dialog(&mut app, DialogOutcome::Button(at));
    assert!(app.overlay.is_none());
    assert_eq!(app.panels[0].path.as_local(), Some(temp.path()));
}

#[test]
fn a_folder_gone_from_under_the_panel_says_which_part_is_gone() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let folder = temp.path().join("was").join("here");
    let error = app.panels[0].change_dir(&VfsPath::local(&folder), None);
    app.show_error("Change directory", &error.unwrap_err());
    finish_waiting(&mut app);
    let lines = texts(the_form(&app).0);
    assert_eq!(lines[0], folder.display().to_string());
    assert_eq!(lines[1], "This path no longer exists:");
    assert_eq!(lines[2], temp.path().join("was").display().to_string());
}
