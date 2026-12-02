use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::Command;
use crate::app::command::Side;
use crate::help::HelpFile;
use crate::settings::Settings;

/// The shipped help files.
fn shipped() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/help")
}

/// An app in a folder of a few files whose program's folder has the shipped help files.
fn app() -> (tempfile::TempDir, App) {
    let temp = tempfile::tempdir().unwrap();
    for name in ["alpha.txt", "beta.txt"] {
        std::fs::write(temp.path().join(name), "x").unwrap();
    }
    let place = crate::lang::Place {
        program: shipped(),
        settings: temp.path().join("settings"),
    };
    crate::lang::start("English", "English", place, "en");
    let app = App::new(temp.path(), 100, 40, &Settings::default());
    (temp, app)
}

fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers));
}

fn shown_topic(app: &App) -> Option<String> {
    match &app.overlay {
        Some(Overlay::Help(window)) => Some(window.place.topic.clone()),
        _ => None,
    }
}

#[test]
fn every_topic_the_program_names_is_in_each_shipped_file() {
    for name in ["NovaEng.hlf", "NovaRus.hlf"] {
        let file = HelpFile::read(&shipped().join(name)).expect(name);
        for topic in Topic::ALL {
            assert!(file.has_topic(topic.name()), "{name}: {topic:?}");
        }
    }
}

#[test]
fn f1_in_fast_find_shows_its_topic_and_esc_gives_the_box_back() {
    let (_temp, mut app) = app();
    press(&mut app, KeyCode::Char('a'), KeyModifiers::ALT);
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(shown_topic(&app).as_deref(), Some("FastFind"));
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    let Some(Overlay::QuickSearch(search)) = &app.overlay else {
        panic!("the fast find box back");
    };
    assert_eq!(search.text, "a");
}

#[test]
fn f1_in_the_sort_menu_and_on_a_failed_command_shows_their_topics() {
    let (_temp, mut app) = app();
    app.execute(Command::SortMenu(Side::Left));
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(shown_topic(&app).as_deref(), Some("PanelCmdSort"));
    app.overlay = None;
    let error = std::io::Error::from(std::io::ErrorKind::NotFound);
    let failure = crate::platform::process::ExecuteFailure::CannotExecute {
        interpreter: false,
        error,
    };
    app.show_run_failure("nothing-here.exe", failure);
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(shown_topic(&app).as_deref(), Some("ErrCannotExecute"));
}

/// F1 shows `topic`; Esc closes the help.
fn f1_shows(app: &mut App, topic: &str, what: &str) {
    press(app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(shown_topic(app).as_deref(), Some(topic), "{what}");
    press(app, KeyCode::Esc, KeyModifiers::NONE);
}

#[test]
fn f1_on_the_tree_the_info_panel_and_quick_view_shows_the_active_panels_topic() {
    let (_temp, mut app) = app();
    press(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL);
    press(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    f1_shows(&mut app, "TreePanel", "the tree");
    press(&mut app, KeyCode::Char('t'), KeyModifiers::CONTROL);
    app.active = Side::Left;
    press(&mut app, KeyCode::Char('l'), KeyModifiers::CONTROL);
    press(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    f1_shows(&mut app, "InfoPanel", "the info panel");
    press(&mut app, KeyCode::F(12), KeyModifiers::CONTROL);
    f1_shows(&mut app, "InfoPanelShowMode", "its Show Info menu");
    app.overlay = None;
    press(&mut app, KeyCode::Char('l'), KeyModifiers::CONTROL);
    app.active = Side::Left;
    press(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    press(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    f1_shows(&mut app, "QViewPanel", "quick view");
}

#[test]
fn f1_in_the_panel_modes_and_the_select_dialog_shows_their_topics() {
    let (_temp, mut app) = app();
    app.execute(Command::PanelModes);
    f1_shows(&mut app, "PanelViewModes", "the modes' list");
    press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    f1_shows(&mut app, "PanelViewModes", "a mode's dialog");
    app.overlay = None;
    app.execute(Command::SelectGroup);
    f1_shows(&mut app, "SelectFiles", "the select dialog");
}

#[test]
fn f1_in_the_menu_bar_and_the_settings_shows_their_topics() {
    let (_temp, mut app) = app();
    app.execute(Command::OpenMenu);
    f1_shows(&mut app, "LeftRightMenu", "the left menu");
    for topic in ["FilesMenu", "CmdMenu", "OptMenu", "LeftRightMenu"] {
        press(&mut app, KeyCode::Right, KeyModifiers::NONE);
        f1_shows(&mut app, topic, "the next menu");
    }
    app.overlay = None;
    for (page, topic) in [
        (crate::app::OptionsPage::System, "SystemSettings"),
        (crate::app::OptionsPage::Confirmations, "ConfirmDlg"),
        (crate::app::OptionsPage::CommandLine, "CmdlineSettings"),
    ] {
        app.execute(Command::Options(page));
        f1_shows(&mut app, topic, "a settings dialog");
        app.overlay = None;
    }
    app.execute(Command::MaskGroups);
    f1_shows(&mut app, "MaskGroupsSettings", "the groups of masks");
    app.overlay = None;
    app.execute(Command::DescriptionFiles);
    f1_shows(&mut app, "FolderDiz", "the description files");
}

#[test]
fn f1_in_the_file_operations_dialogs_and_the_drive_menu_shows_their_topics() {
    let (_temp, mut app) = app();
    press(&mut app, KeyCode::End, KeyModifiers::NONE);
    for (command, topic) in [
        (Command::MakeDir, "MakeFolder"),
        (Command::Copy, "CopyFiles"),
        (Command::Move, "CopyFiles"),
        (Command::Link, "HardSymLink"),
        (Command::Attributes, "FileAttrDlg"),
        (Command::Apply, "ApplyCmd"),
        (Command::ChangeDrive(Side::Left), drive_topics().0),
    ] {
        app.execute(command);
        f1_shows(&mut app, topic, &format!("{command:?}"));
        app.overlay = None;
    }
    app.execute(Command::ChangeDrive(Side::Left));
    press(&mut app, KeyCode::F(9), KeyModifiers::NONE);
    f1_shows(&mut app, drive_topics().1, "the drive menu's options");
}

/// The drive menu's topic and its options' (F9): Linux's location menu has its own for both
/// (far2l's, H1cg).
fn drive_topics() -> (&'static str, &'static str) {
    match crate::platform::volumes::LOCATION_MENU {
        true => ("LocationMenu", "LocationMenu"),
        false => ("DriveDlg", "ChangeDriveMode"),
    }
}

#[test]
fn f1_in_find_the_screens_filters_associations_and_shortcuts_shows_their_topics() {
    let (_temp, mut app) = app();
    for (command, topic) in [
        (Command::FindFile, "FindFile"),
        (Command::FindFolder, "FindFolder"),
        (Command::Screens, "ScrSwitch"),
        (Command::Filter, "FiltersMenu"),
        (Command::FileAssociations, "FileAssoc"),
        (Command::FolderShortcuts, "FolderShortcuts"),
        (Command::ChooseTheme, "Themes"),
        (Command::Languages, "Languages"),
        (Command::ChooseShell, "GuestShell"),
    ] {
        app.execute(command);
        f1_shows(&mut app, topic, &format!("{command:?}"));
        app.overlay = None;
    }
}

/// The editor's file read and laid out (its keys wait until then).
fn settle_editor(app: &mut App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        app.tick();
        let ready = match &mut app.screen {
            Screen::Editor(editor) => {
                editor.text.room.set((40, 5));
                editor.text.settled() && editor.pending.is_none()
            }
            _ => false,
        };
        if ready && !app.is_waiting() {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the editor never opened"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

#[test]
fn f1_in_the_viewer_the_editor_and_their_dialogs_shows_their_topics() {
    let (_temp, mut app) = app();
    press(&mut app, KeyCode::End, KeyModifiers::NONE);
    app.execute(Command::View);
    f1_shows(&mut app, "Viewer", "the viewer");
    for (code, modifiers, topic) in [
        (KeyCode::F(7), KeyModifiers::NONE, "ViewerSearch"),
        (KeyCode::F(8), KeyModifiers::ALT, "ViewerGotoPos"),
        (KeyCode::F(8), KeyModifiers::SHIFT, "CodePagesMenu"),
        (KeyCode::F(4), KeyModifiers::SHIFT, "ViewerMode"),
    ] {
        press(&mut app, code, modifiers);
        f1_shows(&mut app, topic, topic);
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    }
    press(&mut app, KeyCode::F(6), KeyModifiers::NONE);
    settle_editor(&mut app);
    f1_shows(&mut app, "Editor", "the editor");
    for (code, modifiers, topic) in [
        (KeyCode::F(7), KeyModifiers::NONE, "EditorSearch"),
        (KeyCode::F(7), KeyModifiers::CONTROL, "EditorSearch"),
        (KeyCode::F(8), KeyModifiers::ALT, "EditorGotoPos"),
        (KeyCode::F(2), KeyModifiers::SHIFT, "FileSaveAs"),
    ] {
        press(&mut app, code, modifiers);
        f1_shows(&mut app, topic, topic);
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    }
}

/// FAR's `SetHelp` of its plugins' menus: F11's `PluginCommands`, Options' "Plugins configuration"
/// `PluginsConfig`; the program's own Options > Plugins `Plugins`.
#[test]
fn f1_in_the_plugins_menus_shows_their_topics() {
    let (_temp, mut app) = app();
    for (command, topic) in [
        (Command::PluginCommands, "PluginCommands"),
        (Command::PluginsConfig, "PluginsConfig"),
        (Command::Plugins, "Plugins"),
    ] {
        app.execute(command);
        press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
        assert_eq!(shown_topic(&app).as_deref(), Some(topic));
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    }
}

/// API 13: F1 in a plugin's menu with a topic shows the plugin's file there (FAR's `HelpTopic`), Esc
/// gives the menu back; one without a topic keeps F1.
#[test]
fn f1_in_a_plugins_menu_shows_its_topic() {
    use crate::plugin_host::windows::{MenuLine, MenuRequest};
    let (temp, mut app) = app();
    let place = temp.path().join("probe");
    std::fs::create_dir_all(&place).unwrap();
    let text = ".Language=English,English\n@Contents\n$ #Probe#\n here\n\n@Menu\n$ #Menu#\n it\n";
    std::fs::write(place.join("ProbeEng.hlf"), text).unwrap();
    let menu = |help: Option<String>| {
        crate::app::PluginMenu::new(MenuRequest {
            title: "Probe".to_string(),
            lines: vec![MenuLine {
                text: "One".to_string(),
                ..MenuLine::default()
            }],
            help,
            ..MenuRequest::default()
        })
    };
    let link = format!("<{}{}>Menu", place.display(), std::path::MAIN_SEPARATOR);
    app.overlay = Some(Overlay::PluginMenu(Box::new(menu(Some(link)))));
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(shown_topic(&app).as_deref(), Some("Menu"));
    press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(
        matches!(&app.overlay, Some(Overlay::PluginMenu(_))),
        "the menu back"
    );
    app.overlay = Some(Overlay::PluginMenu(Box::new(menu(None))));
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(shown_topic(&app).is_none(), "no topic: no help");
}

#[test]
fn f1_on_the_panels_shows_the_contents_and_one_with_no_topic_keeps_its_key() {
    let (_temp, mut app) = app();
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(shown_topic(&app).as_deref(), Some("Contents"));
    app.overlay = None;
    app.show_dialog(Dialog::message("Plain", vec!["no topic".to_string()]));
    press(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(
        matches!(&app.overlay, Some(Overlay::Dialog(Dialog::Message { title, .. })) if title == "Plain"),
        "the message stays, no help"
    );
}

/// Review H1f: a copy's question about an existing file (it offers Rename) is FAR's
/// `CopyAskOverwrite`, the read-only one (Overwrite without Rename) copy.cpp's `CopyFiles`.
#[test]
fn a_copys_questions_have_far_s_topics() {
    use crate::jobs::transfer::{Answer, Reply};
    let replies = |answers: &[Answer]| -> Vec<Reply> {
        answers.iter().map(|answer| Reply::once(*answer)).collect()
    };
    let existing = replies(&[
        Answer::Overwrite,
        Answer::Skip,
        Answer::Rename,
        Answer::Cancel,
    ]);
    assert_eq!(answer_topic(&existing), Some(Topic::CopyAskOverwrite));
    let read_only = replies(&[Answer::Overwrite, Answer::Skip, Answer::Cancel]);
    assert_eq!(answer_topic(&read_only), Some(Topic::CopyFiles));
    let rights = replies(&[Answer::Elevate, Answer::Skip]);
    assert_eq!(answer_topic(&rights), Some(Topic::ElevationDlg));
    assert_eq!(answer_topic(&replies(&[Answer::Retry, Answer::Skip])), None);
}

/// Review R1v D4, D5: the editor's question on a file changed by another program is FAR's
/// `WarnEditorSavedEx` (its other questions have none); "Error loading plugin" is `ErrLoadPlugin`.
#[test]
fn the_changed_files_question_and_a_plugins_load_failure_have_far_s_topics() {
    use crate::app::editor_save::{AfterSave, PendingSave, SaveQuestion};
    let question = |question| {
        ConfirmAction::EditorSave(Box::new(PendingSave {
            source: None,
            target: None,
            then: AfterSave::Stay,
            asked: Default::default(),
            question,
        }))
    };
    let changed = confirm_topic(&question(SaveQuestion::Changed));
    assert_eq!(changed, Some(Topic::WarnEditorSavedEx));
    assert_eq!(confirm_topic(&question(SaveQuestion::Overwrite)), None);
    assert_eq!(confirm_topic(&question(SaveQuestion::ReadOnly)), None);
    let (_temp, mut app) = app();
    app.show_load_failure(crate::plugin_host::LoadFailure {
        path: "plugins/broken".into(),
        reason: "no library".to_string(),
    });
    f1_shows(&mut app, "ErrLoadPlugin", "the load failure");
}
