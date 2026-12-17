//! The user's links in the drive menu: their lines under the drives, their keys, where each kind goes,
//! submenus opened and left, links moved and deleted, a folder that is not there.

use ratatui::crossterm::event::{KeyCode, KeyModifiers};

use super::*;
use crate::app::dialog::DialogOutcome;
use crate::app::drive::location_keys::tests::{places, press};
use crate::app::fileops::tests::{app_in, submit_dialog};
use crate::app::waiting::finish_waiting;

fn link(kind: &str, name: &str, target: &str) -> DriveLink {
    DriveLink {
        name: name.to_string(),
        kind: kind.to_string(),
        target: target.to_string(),
        ..DriveLink::default()
    }
}

/// An app in a folder with `work\inner` and the links given, its menu for the right panel over the four
/// places of the location menu's tests.
fn menu_app(links: Vec<DriveLink>) -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp.path().join("work").join("inner")).unwrap();
    let mut app = app_in(temp.path());
    app.config.location_menu.links = links;
    app.show_drive_menu(Side::Right, places(), 0);
    (temp, app)
}

fn menu(app: &App) -> &DriveMenu {
    let Some(Overlay::DriveMenu(menu)) = &app.overlay else {
        panic!("the drive menu");
    };
    menu
}

fn labels(app: &App) -> Vec<&str> {
    let lines = &menu(app).links.lines;
    lines.iter().map(|line| line.label.as_str()).collect()
}

/// The cursor on the link named `name`, then the key.
fn on(app: &mut App, name: &str, code: KeyCode, modifiers: KeyModifiers) {
    let Some(Overlay::DriveMenu(menu)) = &mut app.overlay else {
        panic!("the drive menu");
    };
    let line = (menu.links.lines.iter())
        .position(|line| line.label == name)
        .unwrap();
    menu.selected = menu.links_start() + line;
    press(app, code, modifiers);
    finish_waiting(app);
}

fn folder(app: &App, side: Side) -> PathBuf {
    app.panels[side.index()]
        .local_folder()
        .unwrap()
        .to_path_buf()
}

#[test]
fn the_links_come_after_the_places_under_their_title_with_keys_of_their_own() {
    let mut second = link("folder", "", "here");
    second.separator = true;
    let mut third = link("menu", "More", "");
    third.hotkey = "m".to_string();
    let (_temp, app) = menu_app(vec![link("folder", "First", "x"), second, third]);
    let shown = menu(&app);
    assert_eq!(labels(&app), ["Links", "First", "", "here", "More"]);
    assert_eq!(shown.links_start(), 4, "the places first");
    let choosable: Vec<bool> = (0..shown.line_count())
        .map(|line| shown.choosable(line))
        .collect();
    assert_eq!(
        choosable,
        [true, true, true, true, false, true, false, true, true]
    );
    let keys: Vec<Option<char>> = (shown.links.lines.iter()).map(|line| line.hotkey).collect();
    assert_eq!(keys, [None, Some('0'), None, Some('1'), Some('m')]);
    assert_eq!(shown.link_at(7), Some(1));
    assert!(shown.is_submenu(8) && !shown.is_submenu(7));
    let (_temp, none) = menu_app(Vec::new());
    assert!(labels(&none).is_empty(), "no title over no links");
}

#[test]
fn enter_and_the_hotkey_take_the_menus_panel_to_the_folder_with_its_variables() {
    let sign = |name: &str| match crate::platform::process::VARIABLE_SIGN {
        '%' => format!("%{name}%"),
        sign => format!("{sign}{name}"),
    };
    let target = format!("{}{}inner", sign("NC_LINK"), std::path::MAIN_SEPARATOR);
    let (temp, mut app) = menu_app(vec![link("folder", "Inner", &target)]);
    let work = temp.path().join("work");
    app.terminal
        .environment
        .set("NC_LINK", work.to_str().unwrap());
    on(&mut app, "Inner", KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(folder(&app, Side::Right), work.join("inner"));
    assert_eq!(folder(&app, Side::Left), temp.path(), "the other stays");

    app.show_drive_menu(Side::Left, places(), 0);
    press(&mut app, KeyCode::Char('0'), KeyModifiers::NONE);
    finish_waiting(&mut app);
    assert_eq!(folder(&app, Side::Left), work.join("inner"));
    assert!(app.overlay.is_none());
}

#[test]
fn a_folder_that_is_not_there_offers_the_nearest_one_that_is() {
    let (temp, mut app) = menu_app(Vec::new());
    let work = temp.path().join("work");
    let gone = work.join("gone").join("deep");
    app.config.location_menu.links = vec![link("folder", "Gone", gone.to_str().unwrap())];
    app.show_drive_menu(Side::Right, places(), 0);
    on(&mut app, "Gone", KeyCode::Enter, KeyModifiers::NONE);
    let Some(Overlay::Dialog(Dialog::Confirm { lines, .. })) = &app.overlay else {
        panic!("the question");
    };
    assert_eq!(lines[1], gone.display().to_string());
    assert_eq!(lines[3], work.display().to_string());
    submit_dialog(&mut app, DialogOutcome::Button(1));
    assert_eq!(
        folder(&app, Side::Right),
        temp.path(),
        "No: the panel stays"
    );
    app.show_drive_menu(Side::Right, places(), 0);
    on(&mut app, "Gone", KeyCode::Enter, KeyModifiers::NONE);
    submit_dialog(&mut app, DialogOutcome::Button(0));
    assert_eq!(folder(&app, Side::Right), work);
}

#[test]
fn a_file_is_its_folder_and_nothing_at_all_an_error() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("program.exe");
    std::fs::write(&file, "x").unwrap();
    let there = Found::There(temp.path().to_path_buf());
    assert_eq!(nearest_folder(file).unwrap(), there);
    assert_eq!(nearest_folder(temp.path().to_path_buf()).unwrap(), there);
    assert!(nearest_folder(PathBuf::from("no such relative folder")).is_err());
    let special = LinkPlace::Special("nowhere".to_string()).find();
    assert!(special.unwrap_err().to_string().contains("nowhere"));
    let registry = LinkPlace::Registry(r"HKXX\No\Value".to_string(), Box::default()).find();
    assert!(registry.unwrap_err().to_string().contains(r"HKXX\No\Value"));
}

#[test]
fn special_folders_are_the_systems_and_the_other_panels() {
    let (temp, mut app) = menu_app(vec![
        link("special", "", "otherPanel"),
        link("special", "", "home"),
    ]);
    assert_eq!(
        labels(&app),
        ["Links", "The other panel's", "User's folder"]
    );
    let inner = temp.path().join("work").join("inner");
    app.panels[0]
        .change_dir(&VfsPath::local(&inner), None)
        .unwrap();
    on(
        &mut app,
        "The other panel's",
        KeyCode::Enter,
        KeyModifiers::NONE,
    );
    assert_eq!(folder(&app, Side::Right), inner);
    app.show_drive_menu(Side::Right, places(), 0);
    on(
        &mut app,
        "User's folder",
        KeyCode::Enter,
        KeyModifiers::NONE,
    );
    let home = crate::platform::places::special_folder("home").unwrap();
    assert_eq!(folder(&app, Side::Right), home);
}

#[cfg(windows)]
#[test]
fn a_path_from_the_registry_is_gone_to() {
    let value = r"HKLM\Software\Microsoft\Windows NT\CurrentVersion\SystemRoot";
    let (_temp, mut app) = menu_app(vec![link("registry", "System", value)]);
    on(&mut app, "System", KeyCode::Enter, KeyModifiers::NONE);
    let windows = crate::platform::places::special_folder("windows").unwrap();
    let lower = |path: PathBuf| path.to_str().unwrap().to_lowercase();
    assert_eq!(lower(folder(&app, Side::Right)), lower(windows));
}

#[test]
fn a_command_no_plugin_takes_says_so() {
    let (_temp, mut app) = menu_app(vec![link("command", "Run", "noprefix:text")]);
    on(&mut app, "Run", KeyCode::Enter, KeyModifiers::NONE);
    let Some(Overlay::Dialog(Dialog::Message { lines, error, .. })) = &app.overlay else {
        panic!("the error");
    };
    assert!(*error && lines[0].contains("noprefix:text"), "{lines:?}");
}

/// "More" with a submenu "Deep" with a link of its own, after another link.
fn nested() -> Vec<DriveLink> {
    let mut deep = link("menu", "Deep", "");
    deep.links = vec![link("folder", "Bottom", "x")];
    let mut more = link("menu", "More", "");
    more.links = vec![link("folder", "Inside", "x"), deep];
    vec![link("folder", "First", "x"), more]
}

#[test]
fn a_submenu_opens_in_the_menus_place_and_esc_comes_back_to_it() {
    let (_temp, mut app) = menu_app(nested());
    on(&mut app, "More", KeyCode::Right, KeyModifiers::NONE);
    let shown = menu(&app);
    assert_eq!(shown.links.submenu.as_deref(), Some("More"));
    assert!(shown.drives.is_empty() && shown.plugins.is_empty());
    assert_eq!(labels(&app), ["Inside", "Deep"]);
    assert_eq!(menu(&app).links.lines[0].hotkey, Some('0'));
    on(&mut app, "Deep", KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(labels(&app), ["Bottom"]);
    press(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
    assert_eq!(labels(&app), ["Inside", "Deep"]);
    assert_eq!(menu(&app).selected, 1, "on the submenu left");
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    finish_waiting(&mut app);
    let main = menu(&app);
    assert_eq!(main.links.submenu, None);
    assert_eq!(main.link_at(main.selected), Some(1), "on \"More\"");
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.overlay.is_none());
}

#[test]
fn an_empty_submenu_says_how_a_link_comes_into_it() {
    let (_temp, mut app) = menu_app(vec![link("menu", "Empty", "")]);
    on(&mut app, "Empty", KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(labels(&app), ["No links yet: Ins adds one"]);
    assert!(!menu(&app).choosable(0) && !menu(&app).is_empty());
    for key in [KeyCode::Down, KeyCode::Enter, KeyCode::Delete, KeyCode::End] {
        press(&mut app, key, KeyModifiers::NONE);
        assert_eq!(labels(&app).len(), 1, "{key:?} does nothing");
    }
    press(&mut app, KeyCode::Insert, KeyModifiers::NONE);
    assert!(matches!(
        app.overlay,
        Some(Overlay::Dialog(Dialog::Form { .. }))
    ));
}

#[test]
fn ctrl_up_and_down_move_a_link_among_its_own() {
    let (_temp, mut app) = menu_app(nested());
    on(&mut app, "First", KeyCode::Down, KeyModifiers::CONTROL);
    assert_eq!(labels(&app), ["Links", "More", "First"]);
    let shown = menu(&app);
    assert_eq!(shown.link_at(shown.selected), Some(1), "the cursor with it");
    on(&mut app, "First", KeyCode::Down, KeyModifiers::CONTROL);
    on(&mut app, "More", KeyCode::Up, KeyModifiers::CONTROL);
    assert_eq!(labels(&app), ["Links", "More", "First"], "past no end");
    on(&mut app, "More", KeyCode::Enter, KeyModifiers::NONE);
    on(&mut app, "Deep", KeyCode::Up, KeyModifiers::CONTROL);
    assert_eq!(labels(&app), ["Deep", "Inside"]);
    let links = &app.config.location_menu.links;
    assert_eq!(links[0].links[0].name, "Deep", "kept so");
}

#[test]
fn del_asks_first_and_the_menu_comes_back_on_the_next_link() {
    let (_temp, mut app) = menu_app(nested());
    on(&mut app, "More", KeyCode::Enter, KeyModifiers::NONE);
    on(&mut app, "Inside", KeyCode::Delete, KeyModifiers::NONE);
    submit_dialog(&mut app, DialogOutcome::Cancel);
    assert_eq!(labels(&app), ["Inside", "Deep"], "Esc: as it was");
    on(&mut app, "Inside", KeyCode::Delete, KeyModifiers::NONE);
    submit_dialog(&mut app, DialogOutcome::Button(0));
    assert_eq!(labels(&app), ["Deep"]);
    assert_eq!(menu(&app).link_at(menu(&app).selected), Some(0));
    on(&mut app, "Deep", KeyCode::Delete, KeyModifiers::NONE);
    let Some(Overlay::Dialog(Dialog::Confirm { lines, .. })) = &app.overlay else {
        panic!("the question");
    };
    assert!(lines[0].contains("all its links"), "{lines:?}");
    submit_dialog(&mut app, DialogOutcome::Button(0));
    assert!(app.config.location_menu.links[1].links.is_empty());
    assert_eq!(labels(&app), ["No links yet: Ins adds one"]);
}

#[test]
fn a_links_key_is_no_plugins_and_a_drives_is_no_links() {
    let mut taken = Links::of(
        &[link("folder", "One", "x"), link("folder", "Two", "x")],
        None,
    );
    taken.lines[1].hotkey = Some('1');
    taken.give_free_keys(['0', '2'].into_iter());
    assert_eq!(taken.lines[2].hotkey, Some('3'));
    assert_eq!(taken.keys().collect::<Vec<char>>(), ['1', '3']);
}
