//! A plugin's window kept by the program, further: the three seconds a stuck plugin is waited for, the
//! keys a plugin passes, the editor's question before a plugin's file, the window on a file, and the
//! plugin asked for its items once its window closes.

use super::*;

/// The oldest answer awaited made `age` old.
fn awaited_for(app: &mut App, age: Duration) {
    let Screen::Plugin(window) = &mut app.screen else {
        panic!("no plugin window");
    };
    let Some(oldest) = window.pending.front_mut() else {
        panic!("nothing awaited");
    };
    oldest.since = Instant::now().checked_sub(age).unwrap();
}

/// The key names the plugin heard, its frames' draws and the close left out.
fn keys_heard(heard: &Receiver<WindowMessage>) -> (Vec<String>, bool) {
    let mut keys = Vec::new();
    let mut closed = false;
    while let Ok(message) = heard.try_recv() {
        match message {
            WindowMessage::Event {
                kind: WindowEventKind::Key { name, .. },
                ..
            } => keys.push(name),
            WindowMessage::Event { .. } => {}
            WindowMessage::Close => closed = true,
        }
    }
    (keys, closed)
}

/// Review I4: an answer awaited under three seconds leaves Esc the plugin's; at three seconds Esc closes
/// the window; Shift+Esc never does.
#[test]
fn esc_leaves_a_plugin_only_after_three_seconds() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let heard = opened(&mut app);
    let _ = answer(&heard, WindowReply::default(), ' ');
    // The draw asked is never answered.
    awaited_for(&mut app, Duration::from_millis(2500));
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(
        matches!(app.screen, Screen::Plugin(_)),
        "2.5 seconds: the plugin's Esc"
    );
    awaited_for(&mut app, Duration::from_secs(3));
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::SHIFT));
    assert!(
        matches!(app.screen, Screen::Plugin(_)),
        "Shift+Esc: the plugin's"
    );
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(matches!(app.screen, Screen::Panels), "3 seconds: closed");
    let (keys, closed) = keys_heard(&heard);
    assert_eq!(keys, ["Esc", "Shift+Esc"]);
    assert!(closed, "the plugin told its window closed");
}

/// Review I4: a passed F10 closes the window as Esc does; a passed Shift+Esc or Shift+F10 does not.
#[test]
fn a_passed_f10_closes_the_window_and_shifted_keys_do_not() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let heard = opened(&mut app);
    let _ = answer(&heard, WindowReply::default(), ' ');
    let _ = answer(&heard, WindowReply::default(), ' ');
    let pass = WindowReply {
        pass: true,
        ..WindowReply::default()
    };
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::SHIFT));
    let _ = answer(&heard, pass.clone(), ' ');
    app.pump_plugin_window();
    assert!(
        matches!(app.screen, Screen::Plugin(_)),
        "a passed Shift+Esc: stays"
    );
    app.handle_key(KeyEvent::new(KeyCode::F(10), KeyModifiers::SHIFT));
    let _ = answer(&heard, pass.clone(), ' ');
    app.pump_plugin_window();
    assert!(
        matches!(app.screen, Screen::Plugin(_)),
        "a passed Shift+F10: stays"
    );
    app.handle_key(KeyEvent::new(KeyCode::F(10), KeyModifiers::NONE));
    let f10 = answer(&heard, pass, ' ');
    assert!(matches!(f10, WindowEventKind::Key { ref name, .. } if name == "F10"));
    app.pump_plugin_window();
    assert!(matches!(app.screen, Screen::Panels), "a passed F10: closed");
    assert!(matches!(heard.try_recv(), Ok(WindowMessage::Close)));
}

/// A key the plugin answered without passing it stays the plugin's, Esc too.
#[test]
fn an_esc_not_passed_stays_the_plugins() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let heard = opened(&mut app);
    let _ = answer(&heard, WindowReply::default(), ' ');
    let _ = answer(&heard, WindowReply::default(), ' ');
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let _ = answer(&heard, WindowReply::default(), ' ');
    app.pump_plugin_window();
    assert!(matches!(app.screen, Screen::Plugin(_)));
}

/// Review I2 with I3: the editor opened after its question has the plugin's title and code page.
#[test]
fn an_editor_opened_after_its_question_has_the_plugins_title() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("memo.txt");
    std::fs::write(&path, "a").unwrap();
    let mut app = app_in(temp.path());
    app.config.editor_settings.read_only_warn = true;
    let writable = std::fs::metadata(&path).unwrap().permissions();
    let mut permissions = writable.clone();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions).unwrap();
    let (reply, ended) = channel();
    let request = OpenFileRequest {
        path: path.clone(),
        title: Some("NOTES of 7".to_string()),
        edit: true,
        code_page: Some(866),
    };
    app.open_plugin_file(request, reply);
    assert!(app.overlay.is_some(), "the read-only question");
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    app.pump_plugin_window();
    let Screen::Editor(editor) = &app.screen else {
        panic!("no editor");
    };
    assert_eq!(editor.plugin_bars.title.as_deref(), Some("NOTES of 7"));
    assert_eq!(editor.text.kept_page, Some(866));
    assert!(ended.try_recv().is_err(), "the editor waited for");
    std::fs::set_permissions(&path, writable).unwrap();
}

/// The viewer or the editor on a file, the one in front first; none when no window has it.
#[test]
fn the_window_on_a_file_is_the_one_in_front_first() {
    let temp = tempfile::tempdir().unwrap();
    let (a, b) = (temp.path().join("a.txt"), temp.path().join("b.txt"));
    std::fs::write(&a, "a").unwrap();
    std::fs::write(&b, "b").unwrap();
    let mut app = app_in(temp.path());
    assert_eq!(app.window_on_file(&a), None, "the panels only");
    app.view_file(&a, false);
    let viewer = app.front_window();
    assert_eq!(app.window_on_file(&a), Some(viewer));
    app.edit_file(&b, false);
    let editor = app.front_window();
    assert_ne!(editor, viewer);
    assert_eq!(app.window_on_file(&a), Some(viewer), "behind");
    assert_eq!(app.window_on_file(&b), Some(editor), "in front");
    assert_eq!(app.window_on_file(&temp.path().join("c.txt")), None);
    app.edit_file(&a, false);
    let front = app.front_window();
    assert!(matches!(app.screen, Screen::Editor(_)));
    assert_eq!(
        app.window_on_file(&a),
        Some(front),
        "the one in front first"
    );
}

/// Review M9: the plugin whose window closes is asked for its items anew (F9 in its window may have
/// changed them), the answer taken as it comes.
#[test]
fn a_plugins_window_closed_asks_its_items_again() {
    use crate::plugin_host::tests::{load, plugins_with_probe};
    let plugins = plugins_with_probe(|_| {});
    let commands = plugins.path().join("probe").join("commands.txt");
    std::fs::write(&commands, "One").unwrap();
    let mut app = app_in(plugins.path());
    app.set_plugins(load(plugins.path(), &|_| true));
    let name = app.plugins.host.plugins[0].name.clone();
    assert_eq!(app.plugins.host.plugins[0].commands, ["One"]);
    let (talk, heard) = channel();
    let request = WindowRequest {
        title: "Probe".to_string(),
        help: None,
    };
    app.open_plugin_window(name, request, talk);
    let _ = answer(&heard, WindowReply::default(), ' ');
    let _ = answer(&heard, WindowReply::default(), ' ');
    std::fs::write(&commands, "One\nTwo").unwrap();
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let close = WindowReply {
        close: true,
        ..WindowReply::default()
    };
    let _ = answer(&heard, close, ' ');
    app.pump_plugin_window();
    assert!(matches!(app.screen, Screen::Panels));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !app.plugins.host.pump_items() {
        assert!(Instant::now() < deadline, "the plugin asked again");
        let _ = app.plugins.host.take_event();
        std::thread::yield_now();
    }
    assert_eq!(app.plugins.host.plugins[0].commands, ["One", "Two"]);
}
