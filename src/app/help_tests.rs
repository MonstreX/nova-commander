use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::console_input::{Mouse, MouseAction};
use crate::app::{Command, Dialog};
use crate::platform::input::MouseButtons;
use crate::settings::Settings;

const FILE: &str = ".Language=English,English\n\
@Contents\n$^#The program#\n ~One~@One@ and ~Two~@Two@ and ~Gone~@Gone@\n\n\
@One\n$ #One topic#\n first, ~to two~@Two@\n\n\
@Two\n$ #Two topic#\n second\n find me here\n\n\
@Help\n$ #How to use help#\n keys\n\n\
@Long\n$ #Long#\n~A~@One@\n";

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// An app whose program's folder (a temporary one) has the help file `text`, 100 by 40.
fn app_with(temp: &tempfile::TempDir, text: &str) -> App {
    let program = temp.path().join("program");
    std::fs::create_dir_all(&program).unwrap();
    std::fs::write(program.join("NovaEng.hlf"), text).unwrap();
    let place = crate::lang::Place {
        program,
        settings: temp.path().join("settings"),
    };
    crate::lang::start("English", "English", place, "en");
    App::new(temp.path(), 100, 40, &Settings::default())
}

fn window(app: &App) -> &HelpWindow {
    let Some(Overlay::Help(window)) = &app.overlay else {
        panic!("no help");
    };
    window
}

fn selected(app: &App) -> Option<String> {
    let window = window(app);
    (window.place.selected)
        .and_then(|at| window.links.get(at))
        .map(|link| link.topic.clone())
}

#[test]
fn f1_opens_the_contents_in_fars_window_and_esc_closes_it() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    let shown = window(&app);
    assert!(shown.shown);
    assert_eq!(shown.place.topic, "Contents");
    assert_eq!(
        (
            shown.frame.x,
            shown.frame.y,
            shown.frame.width,
            shown.frame.height
        ),
        (4, 2, 92, 36),
        "FAR's {{4, 2, ScrX - 4, ScrY - 2}}"
    );
    assert_eq!(shown.page.fixed, 1);
    assert_eq!(
        selected(&app).as_deref(),
        Some("One"),
        "the first link chosen"
    );
    app.handle_key(key(KeyCode::Esc));
    assert!(app.overlay.is_none());
}

#[test]
fn tab_chooses_the_links_enter_follows_one_and_bs_comes_back() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(selected(&app).as_deref(), Some("Two"));
    app.handle_key(key(KeyCode::BackTab));
    assert_eq!(selected(&app).as_deref(), Some("One"));
    app.handle_key(key(KeyCode::BackTab));
    assert_eq!(
        selected(&app).as_deref(),
        Some("One"),
        "none before it: as it was"
    );
    app.handle_key(key(KeyCode::Tab));
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(window(&app).place.topic, "Two");
    app.handle_key(key(KeyCode::Backspace));
    assert_eq!(window(&app).place.topic, "Contents");
    assert_eq!(
        selected(&app).as_deref(),
        Some("Two"),
        "the place it was left at"
    );
    app.handle_key(KeyEvent::new(KeyCode::F(1), KeyModifiers::ALT));
    assert!(app.overlay.is_none(), "nothing before: the help closes");
}

#[test]
fn a_topic_not_found_is_told_and_the_window_stays_where_it_was() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    app.handle_key(key(KeyCode::Tab));
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(selected(&app).as_deref(), Some("Gone"));
    app.handle_key(key(KeyCode::Enter));
    let Some(Dialog::Message { lines, .. }) = &window(&app).message else {
        panic!("no message");
    };
    assert_eq!(lines, &["Requested help topic not found:", "Gone"]);
    app.handle_key(key(KeyCode::Enter));
    assert!(window(&app).message.is_none());
    assert_eq!(window(&app).place.topic, "Contents");
}

#[test]
fn f1_how_to_use_help_and_shift_f1_the_contents() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    app.handle_key(key(KeyCode::F(1)));
    assert_eq!(window(&app).place.topic, "Help");
    app.handle_key(KeyEvent::new(KeyCode::F(1), KeyModifiers::SHIFT));
    assert_eq!(window(&app).place.topic, "Contents");
    app.handle_key(key(KeyCode::Backspace));
    assert_eq!(window(&app).place.topic, "Help");
}

/// FAR's Shift+F2: the loaded plugins' help files that name their `.PluginContents`, sorted, each a
/// link to its contents; one without it, a plugin without a help file and a folder of no plugin loaded
/// (review R1v D9: FAR's `HIDX_PLUGINS` goes through the plugins loaded) are left out.
#[test]
fn shift_f2_lists_the_plugins_help_and_enter_opens_one() {
    use crate::plugin_host::tests::{install_probe, load};
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    let plugins = temp.path().join("program").join("plugins");
    let help = |folder: &str, header: &str| {
        let place = plugins.join(folder);
        std::fs::create_dir_all(&place).unwrap();
        let text = format!(".Language=English,English\n{header}\n@Contents\n$ #{folder}#\n here\n");
        std::fs::write(place.join(format!("{folder}Eng.hlf")), text).unwrap();
    };
    for name in ["hlpzeta", "hlpalign", "hlpquiet", "hlpbare"] {
        let manifest =
            format!(r#"{{"name": "{name}", "version": "1", "api": 19, "library": "probe"}}"#);
        install_probe(&plugins, name, &manifest);
    }
    help("hlpzeta", ".PluginContents=Zeta plugin");
    help("hlpalign", ".PluginContents=Align");
    help("hlpquiet", "");
    help("notloaded", ".PluginContents=Not loaded");
    app.set_plugins(load(&plugins, &|_| true));
    app.execute(Command::Help);
    app.handle_key(KeyEvent::new(KeyCode::F(2), KeyModifiers::SHIFT));
    let shown = window(&app);
    assert_eq!(shown.place.topic, PLUGIN_CONTENTS);
    let named: Vec<&str> = (shown.page.lines.iter())
        .filter_map(|line| line.trim_start().strip_prefix('~')?.split('~').next())
        .collect();
    assert_eq!(named, ["Align", "Zeta plugin"]);
    assert_eq!(shown.page.lines[0], "^#Plugins help#");
    app.handle_key(key(KeyCode::Enter));
    let shown = window(&app);
    assert_eq!(
        (shown.place.folder.as_path(), shown.place.topic.as_str()),
        (plugins.join("hlpalign").as_path(), "Contents")
    );
    app.handle_key(key(KeyCode::Backspace));
    assert_eq!(window(&app).place.topic, PLUGIN_CONTENTS);
    assert_eq!(
        selected(&app)
            .as_deref()
            .map(|link| link.ends_with(">Contents")),
        Some(true)
    );
    app.handle_key(key(KeyCode::Backspace));
    assert_eq!(window(&app).place.topic, "Contents");
    assert_eq!(
        selected(&app).as_deref(),
        Some("One"),
        "the program's own again"
    );
}

#[test]
fn the_help_over_a_dialog_gives_it_back_as_it_was() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.show_dialog(Dialog::message("Under", vec!["kept".to_string()]));
    app.open_help(":Two");
    assert_eq!(window(&app).place.topic, "Two");
    app.handle_key(key(KeyCode::F(10)));
    let Some(Overlay::Dialog(Dialog::Message { title, .. })) = &app.overlay else {
        panic!("the dialog under it");
    };
    assert_eq!(title, "Under");
}

#[test]
fn no_help_file_or_no_topic_is_told_and_closes_with_its_message() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    std::fs::remove_file(temp.path().join("program").join("NovaEng.hlf")).unwrap();
    app.execute(Command::Help);
    let Some(Dialog::Message { lines, .. }) = &window(&app).message else {
        panic!("no message");
    };
    assert_eq!(lines[0], "Cannot open the file");
    assert!(!window(&app).shown);
    app.handle_key(key(KeyCode::Enter));
    assert!(app.overlay.is_none());

    let mut app = app_with(&temp, FILE);
    app.open_help("Nowhere");
    assert!(window(&app).message.is_some());
    app.handle_key(key(KeyCode::Esc));
    assert!(app.overlay.is_none());
}

#[test]
fn f7_finds_the_topics_with_the_text_as_links() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    app.handle_key(key(KeyCode::F(7)));
    assert!(window(&app).search.is_some());
    for ch in "find me".chars() {
        app.handle_key(key(KeyCode::Char(ch)));
    }
    app.handle_key(key(KeyCode::Enter));
    let shown = window(&app);
    assert!(shown.search.is_none());
    assert_eq!(shown.page.lines, ["^ #find me#", "   ~Two topic~@Two@"]);
    assert_eq!(selected(&app).as_deref(), Some("Two"));
    assert_eq!(
        app.remembered.help_search.text, "find me",
        "kept for the next"
    );
    // Review R1v D7: F7 over its own results does nothing (FAR's `FoundContents`).
    app.handle_key(key(KeyCode::F(7)));
    assert!(window(&app).search.is_none(), "not again over the results");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(window(&app).place.topic, "Two");
}

#[test]
fn f5_fills_the_screen_and_is_kept() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    app.handle_key(key(KeyCode::F(5)));
    let frame = window(&app).frame;
    assert_eq!(
        (frame.x, frame.y, frame.width, frame.height),
        (0, 0, 100, 40)
    );
    assert!(app.to_settings().dialog_switches.help_full_screen);
    app.handle_key(key(KeyCode::Esc));
    app.execute(Command::Help);
    assert!(window(&app).full_screen, "the next help as it was left");
}

/// A topic longer than its window: the lines scroll, the link chosen follows the screen.
#[test]
fn the_keys_scroll_a_long_topic_and_keep_a_link_on_the_screen() {
    let temp = tempfile::tempdir().unwrap();
    let body: String = (0..100).map(|line| format!("@-\nline {line}\n")).collect();
    let text = format!("{FILE}@Many\n$ #Many#\n ~top~@One@\n{body} ~bottom~@Two@\n");
    let mut app = app_with(&temp, &text);
    app.open_help(":Many");
    let height = window(&app).body_height();
    assert_eq!(height, 36 - 2 - 2, "the title and its line off the body");
    assert_eq!(selected(&app).as_deref(), Some("One"));
    app.handle_key(key(KeyCode::PageDown));
    assert_eq!(window(&app).place.top, height - 1);
    assert_eq!(selected(&app), None, "no link on that screen");
    app.handle_key(key(KeyCode::End));
    assert_eq!(window(&app).place.top, window(&app).max_top());
    assert_eq!(selected(&app).as_deref(), Some("Two"));
    app.handle_key(key(KeyCode::Home));
    assert_eq!(window(&app).place.top, 0);
    app.handle_key(key(KeyCode::Tab));
    assert_eq!(
        selected(&app).as_deref(),
        Some("Two"),
        "Tab scrolls to the next link"
    );
    assert_eq!(window(&app).place.top, window(&app).max_top());
    app.handle_key(key(KeyCode::Up));
    assert_eq!(window(&app).place.top, window(&app).max_top() - 1);
}

fn mouse(column: u16, row: u16, left: bool, action: MouseAction) -> Mouse {
    let buttons = MouseButtons {
        left,
        right: false,
        middle: false,
    };
    Mouse {
        column,
        row,
        buttons,
        pressed: buttons,
        action,
        modifiers: KeyModifiers::NONE,
    }
}

#[test]
fn a_click_on_a_link_follows_it_and_one_outside_closes_the_help() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    // " ~One~@One@ and ~Two~@Two@": "Two" at the canvas's columns 9-11, the body's first row
    // under the title and its line (the window's row 3).
    let (column, row) = (4 + 1 + 10, 2 + 3);
    app.handle_mouse(mouse(column, row, true, MouseAction::Button));
    assert_eq!(selected(&app).as_deref(), Some("Two"));
    app.handle_mouse(mouse(column, row, false, MouseAction::Button));
    assert_eq!(window(&app).place.topic, "Two");
    app.handle_mouse(mouse(0, 0, true, MouseAction::Button));
    assert!(app.overlay.is_none());
}

/// Review R1v D8: the middle button follows the link chosen, as Enter (FAR's `Help::ProcessMouse`),
/// wherever it is pressed.
#[test]
fn the_middle_button_follows_the_link_chosen() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    app.execute(Command::Help);
    let chosen = selected(&app);
    assert!(chosen.is_some());
    let mut middle = mouse(0, 0, false, MouseAction::Button);
    middle.buttons.middle = true;
    middle.pressed.middle = true;
    app.handle_mouse(middle);
    assert!(app.overlay.is_some(), "not a click outside");
    assert_eq!(Some(window(&app).place.topic.clone()), chosen);
}

/// FAR's `FHELP_CUSTOMFILE` (hlfviewer's): `<file.hlf>Topic` opens that very file, whatever its
/// language and whatever else its folder holds; its own links stay in it.
#[test]
fn a_link_naming_a_hlf_file_opens_that_file() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    let folder = temp.path().join("drafts");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("AEng.hlf"),
        ".Language=English,English\n@Contents\n$ #A#\n",
    )
    .unwrap();
    let draft = folder.join("Draft.hlf");
    let text = ".Language=German,Deutsch\n@Contents\n$ #Draft#\n ~Next~@Next@\n\n@Next\n$ #Next#\n";
    std::fs::write(&draft, text).unwrap();
    app.open_help(&format!("<{}>Contents", draft.display()));
    assert_eq!(window(&app).place.folder, draft);
    assert_eq!(window(&app).page.lines[0], " #Draft#");
    app.handle_key(key(KeyCode::Enter));
    assert_eq!(window(&app).place.topic, "Next");
    assert_eq!(window(&app).place.folder, draft, "its own link");

    app.handle_key(key(KeyCode::Esc));
    app.open_help(&format!("<{}>Contents", folder.join("Gone.hlf").display()));
    let Some(Dialog::Message { lines, .. }) = &window(&app).message else {
        panic!("no message");
    };
    assert!(lines[1].ends_with("Gone.hlf"), "{lines:?}");
}

/// Review H1f: a relative `<folder\>Topic` link in a file opened as itself goes from the file's folder
/// (FAR's `strHelpPath`), not from the file; a topic missing there shows that file's contents.
#[test]
fn a_relative_link_in_a_file_opened_as_itself_goes_from_its_folder() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    let drafts = temp.path().join("drafts");
    let other = drafts.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(
        other.join("OtherEng.hlf"),
        ".Language=English,English\n@Contents\n$ #Other contents#\n",
    )
    .unwrap();
    let separator = std::path::MAIN_SEPARATOR;
    let draft = drafts.join("Draft.hlf");
    let text =
        format!(".Language=English,English\n@Contents\n$ #Draft#\n ~O~@<other{separator}>Gone@\n");
    std::fs::write(&draft, text).unwrap();
    app.open_help(&format!("<{}>Contents", draft.display()));
    app.handle_key(key(KeyCode::Enter));
    assert!(window(&app).message.is_none(), "opened");
    assert_eq!(window(&app).place.folder, other);
    assert_eq!(window(&app).place.topic, "Contents", "its contents");
}

/// Review R1v B2: a link into another help file of the user's (outside the program's folder) is read
/// off the screen's thread under a waiting window, then followed; the program's own links at once.
#[test]
fn a_link_into_a_users_help_file_is_read_ahead_then_followed() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    let drafts = temp.path().join("drafts");
    std::fs::create_dir_all(&drafts).unwrap();
    let other = drafts.join("Other.hlf");
    std::fs::write(&other, ".Language=English,English\n@Contents\n$ #Other#\n").unwrap();
    let draft = drafts.join("Draft.hlf");
    let text = format!(
        ".Language=English,English\n@Contents\n$ #Draft#\n ~O~@<{}>Contents@\n",
        other.display()
    );
    std::fs::write(&draft, text).unwrap();
    let link = format!("<{}>Contents", draft.display());
    assert_eq!(app.help_to_read(&link), Some(draft.clone()));
    assert_eq!(app.help_to_read(":Contents"), None, "the program's own");
    app.open_help(&link);
    app.handle_key(key(KeyCode::Enter));
    // In tests the waiting's quick part is long enough for the reading to end in it.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while window(&app).place.folder != other {
        assert!(std::time::Instant::now() < deadline, "never read");
        app.tick();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(window(&app).page.lines[0], " #Other#");
    // Review R1v.7: back to the user's file is no reading again (gone from the disk, still shown).
    std::fs::remove_file(&draft).unwrap();
    std::fs::remove_file(&other).unwrap();
    app.handle_key(key(KeyCode::Backspace));
    assert_eq!(window(&app).place.folder, draft);
    assert_eq!(window(&app).page.lines[0], " #Draft#");
    let folder = format!("<{}>Contents", temp.path().join("nowhere").display());
    assert!(
        app.help_to_read(&folder).is_some(),
        "a folder of the user's too"
    );
}

/// Review H1f: the help opened at a topic its file has not tells so, without the contents in its
/// place (FAR's `ShowHelp` without `FHELP_USECONTENTS`).
#[test]
fn the_help_opened_at_a_missing_topic_says_so() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_with(&temp, FILE);
    let folder = temp.path().join("plug");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("PlugEng.hlf"),
        ".Language=English,English\n@Contents\n$ #Plug#\n",
    )
    .unwrap();
    app.open_help(&format!(
        "<{}{}>Missing",
        folder.display(),
        std::path::MAIN_SEPARATOR
    ));
    assert!(window(&app).message.is_some(), "told");
}
