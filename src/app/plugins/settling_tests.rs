//! A copy dialog with a server's side and its plugin's transfer settings (ADR-0037): the side found for
//! a target the program copies into, the settings taken into the dialog when the plugin answers, Esc
//! keeping them, a failure said, a plugin no longer there leaving the dialog as it is.

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use crate::app::dialog::{ConfirmAction, Dialog, FormAction};
use crate::app::fileops::tests::app_in;
use crate::app::form::Control;
use crate::app::plugins::keys::WaitKind;
use crate::app::transfer_dialog::{Operation, PluginTarget, SECURITY_DEFAULT};
use crate::app::{App, Overlay};
use crate::plugin_host::Event;
use crate::vfs::VfsPath;
use crate::vfs::transfer_settings::{NameCase, TransferSettings};

/// The settings' line of the copy dialog.
const SUMMARY: usize = SECURITY_DEFAULT;
/// "Transfer settings...".
const BUTTON: usize = SECURITY_DEFAULT - 1;

/// F5's dialog of `a.txt` into a server's folder the program copies into, its plugin not loaded:
/// shown as it is.
fn copy_dialog() -> (App, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("a.txt"), "a").unwrap();
    let mut app = app_in(temp.path());
    let target = PluginTarget {
        text: "sftp:".to_string(),
        dir: VfsPath::in_session("netway", "r1", "/home"),
        takes_paths: true,
        program_copies: true,
    };
    let source = VfsPath::local(temp.path().join("a.txt"));
    app.ask_transfer_of(Operation::Copy, vec![source], "sftp:", true, Some(target));
    (app, temp)
}

fn shown(app: &App) -> &Dialog {
    match &app.overlay {
        Some(Overlay::Dialog(dialog)) => dialog,
        _ => panic!("a dialog up"),
    }
}

fn settings_of(dialog: &Dialog) -> (&TransferSettings, String) {
    let Dialog::Form {
        form,
        action: FormAction::Transfer {
            remote: Some(side), ..
        },
    } = dialog
    else {
        panic!("a copy dialog with a server's side: {dialog:?}");
    };
    let Some(Control::Text(line)) = form.control(SUMMARY) else {
        panic!("the settings' line");
    };
    (&side.settings, line.clone())
}

/// The dialog shown taken off and waited for as the plugin's answer.
fn wait_with_dialog(app: &mut App, show: bool, ask: bool) -> u64 {
    let Some(Overlay::Dialog(dialog)) = app.overlay.take() else {
        panic!("a dialog up");
    };
    let kind = WaitKind::Settings {
        dialog: Box::new(dialog),
        show,
        ask,
    };
    app.wait_for_plugin(kind, "netway", app.active, KeyEvent::from(KeyCode::F(5)))
}

fn settled(app: &mut App, serial: u64, result: Result<Option<TransferSettings>, String>) {
    app.plugin_settled(Event::Settled {
        plugin: "netway".to_string(),
        serial,
        result,
    });
}

#[test]
fn a_target_the_program_copies_into_is_the_servers_side() {
    let (app, _temp) = copy_dialog();
    let Dialog::Form {
        form,
        action: FormAction::Transfer { remote, .. },
    } = shown(&app)
    else {
        panic!("the copy dialog");
    };
    let side = remote.as_ref().expect("a server's side");
    assert!(side.upload, "into the server");
    assert_eq!(side.path, VfsPath::in_session("netway", "r1", "/home"));
    assert_eq!(
        side.settings,
        TransferSettings::default(),
        "no plugin: the defaults"
    );
    assert!(matches!(form.control(BUTTON), Some(Control::Button { .. })));
}

#[test]
fn the_plugins_settings_come_into_the_dialog_and_esc_keeps_them() {
    let (mut app, _temp) = copy_dialog();
    let serial = wait_with_dialog(&mut app, true, true);
    let chosen = TransferSettings {
        name_case: NameCase::Lower,
        summary: "Transfer type: Text".to_string(),
        ..TransferSettings::default()
    };
    settled(&mut app, serial, Ok(Some(chosen.clone())));
    assert!(app.plugins.key_wait.is_none(), "the wait ended");
    let (settings, line) = settings_of(shown(&app));
    assert_eq!((settings, line.as_str()), (&chosen, "Transfer type: Text"));
    let serial = wait_with_dialog(&mut app, true, true);
    settled(&mut app, serial, Ok(None));
    assert_eq!(settings_of(shown(&app)).0, &chosen, "Esc: as they were");
}

/// U5 review: the plugin's dialog of the settings failing keeps the copy dialog (its target, its boxes)
/// behind the message, back as it was when the message closes.
#[test]
fn a_failed_settings_dialog_brings_the_copy_dialog_back() {
    let (mut app, _temp) = copy_dialog();
    let before = shown(&app).clone();
    let serial = wait_with_dialog(&mut app, true, true);
    settled(&mut app, serial, Err("the server went away".to_string()));
    let message = shown(&app).clone();
    let Dialog::Confirm { lines, action, .. } = &message else {
        panic!("the failure said: {message:?}");
    };
    assert_eq!(lines, &["the server went away".to_string()]);
    assert_eq!(
        action,
        &ConfirmAction::BackToDialog(Box::new(before.clone()))
    );
    app.drive_dialog_cancelled(&message);
    assert_eq!(shown(&app), &before, "Esc: the copy dialog as it was");
}

#[test]
fn a_failure_is_said_and_an_answer_no_longer_waited_for_is_let_be() {
    let (mut app, _temp) = copy_dialog();
    let serial = wait_with_dialog(&mut app, true, false);
    settled(&mut app, serial, Err("the server went away".to_string()));
    assert!(
        matches!(shown(&app), Dialog::Message { lines, error: true, .. }
            if lines == &["the server went away".to_string()]),
        "the failure said"
    );
    app.overlay = None;
    settled(&mut app, serial + 7, Ok(Some(TransferSettings::default())));
    assert!(
        app.overlay.is_none(),
        "nothing shown for a press not waited for"
    );
}

/// A copy started without its dialog (a drop): the plugin's defaults come, and the copy starts as its
/// button would start it - no copy dialog shown.
#[test]
fn settings_waited_for_without_the_dialog_start_the_copy() {
    let (mut app, _temp) = copy_dialog();
    let serial = wait_with_dialog(&mut app, false, false);
    settled(&mut app, serial, Ok(Some(TransferSettings::default())));
    assert!(app.plugins.key_wait.is_none(), "the wait ended");
    let copy_dialog_up = matches!(
        &app.overlay,
        Some(Overlay::Dialog(Dialog::Form {
            action: FormAction::Transfer { .. },
            ..
        }))
    );
    assert!(!copy_dialog_up, "started, not shown");
    assert_eq!(app.tasks.len(), 1, "the copy started");
}

#[test]
fn the_settings_button_with_its_plugin_gone_leaves_the_dialog_as_it_is() {
    let (mut app, _temp) = copy_dialog();
    let Some(Overlay::Dialog(Dialog::Form { form, action })) = app.overlay.take() else {
        panic!("the copy dialog");
    };
    app.finish_transfer_form(action, &form, Some(BUTTON));
    assert!(app.plugins.key_wait.is_none(), "nobody to wait for");
    let (settings, _) = settings_of(shown(&app));
    assert_eq!(settings, &TransferSettings::default());
}
