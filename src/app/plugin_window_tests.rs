//! A plugin's own window (API 17, ADR-0038) as the program keeps it: the plugin's side played by a
//! channel answering as a handler would.

use std::sync::mpsc::{Receiver, channel};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::fileops::tests::app_in;
use crate::plugin_host::plugin_window::{Cell, CellColor};

/// The next event the plugin hears, answered with `reply` (a draw's frame filled with `fill`).
fn answer(heard: &Receiver<WindowMessage>, reply: WindowReply, fill: char) -> WindowEventKind {
    match heard.try_recv() {
        Ok(WindowMessage::Event { kind, reply: to }) => {
            let mut reply = reply;
            if let WindowEventKind::Draw { width, height, .. } = kind {
                let cell = Cell {
                    ch: fill,
                    fg: CellColor::Rgb(255, 0, 0),
                    ..Cell::BLANK
                };
                reply.frame = Some(Frame {
                    width,
                    height,
                    cells: vec![cell; usize::from(width) * usize::from(height)],
                });
            }
            to.send(reply).unwrap();
            kind
        }
        Ok(WindowMessage::Close) => panic!("closed"),
        Err(error) => panic!("nothing heard: {error}"),
    }
}

fn opened(app: &mut App) -> Receiver<WindowMessage> {
    let (talk, heard) = channel();
    let request = WindowRequest {
        title: "Table".to_string(),
        help: None,
    };
    app.open_plugin_window("dbf".to_string(), request, talk);
    heard
}

fn window(app: &App) -> &PluginWindow {
    match &app.screen {
        Screen::Plugin(window) => window,
        _ => panic!("no plugin window in front"),
    }
}

#[test]
fn the_window_opens_asks_a_frame_and_shows_it() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.layout.width = 20;
    app.layout.height = 5;
    let heard = opened(&mut app);
    let init = answer(&heard, WindowReply::default(), ' ');
    assert_eq!(
        init,
        WindowEventKind::Init {
            width: 20,
            height: 5
        }
    );
    let draw = answer(&heard, WindowReply::default(), 'x');
    assert_eq!(
        draw,
        WindowEventKind::Draw {
            width: 20,
            height: 5,
            graphics: Graphics::default(),
            screen: None,
        }
    );
    assert!(window(&app).frame.is_none(), "blank until the frame comes");
    assert!(app.pump_plugin_window());
    let frame = window(&app).frame.clone().unwrap();
    assert_eq!(frame.cell(3, 2).ch, 'x');
    assert_eq!(frame.cell(30, 2), Cell::BLANK, "outside: blank");
    assert!(app.plugin_window_up());
    assert!(!app.front_can_lose_focus(), "modal, as FAR's plugins");
}

#[test]
fn a_key_goes_to_the_plugin_and_its_answer_draws_and_closes() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let heard = opened(&mut app);
    let _ = answer(&heard, WindowReply::default(), ' ');
    let _ = answer(&heard, WindowReply::default(), 'a');
    app.pump_plugin_window();
    app.handle_key(KeyEvent::new(KeyCode::F(7), KeyModifiers::CONTROL));
    let redraw = WindowReply {
        draw: true,
        title: Some("Search".to_string()),
        ..WindowReply::default()
    };
    let key = answer(&heard, redraw, ' ');
    assert_eq!(
        key,
        WindowEventKind::Key {
            name: "Ctrl+F7".to_string(),
            ch: None
        }
    );
    app.pump_plugin_window();
    assert_eq!(window(&app).title, "Search");
    let _ = answer(&heard, WindowReply::default(), 'b');
    app.pump_plugin_window();
    assert_eq!(window(&app).frame.clone().unwrap().cell(0, 0).ch, 'b');
    app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));
    let typed = answer(
        &heard,
        WindowReply {
            close: true,
            ..WindowReply::default()
        },
        ' ',
    );
    assert_eq!(
        typed,
        WindowEventKind::Key {
            name: "q".to_string(),
            ch: Some('q')
        }
    );
    app.pump_plugin_window();
    assert!(
        matches!(app.screen, Screen::Panels),
        "closed: the panels back"
    );
    assert!(app.front_can_lose_focus());
}

#[test]
fn a_tick_comes_when_asked_and_a_resize_asks_a_frame() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.layout.width = 10;
    app.layout.height = 4;
    let heard = opened(&mut app);
    let tick = WindowReply {
        tick: Some(1),
        ..WindowReply::default()
    };
    let _ = answer(&heard, tick, ' ');
    let _ = answer(&heard, WindowReply::default(), ' ');
    app.pump_plugin_window();
    std::thread::sleep(Duration::from_millis(5));
    app.pump_plugin_window();
    assert_eq!(
        answer(&heard, WindowReply::default(), ' '),
        WindowEventKind::Tick
    );
    app.layout.width = 12;
    app.pump_plugin_window();
    assert_eq!(
        answer(&heard, WindowReply::default(), ' '),
        WindowEventKind::Resize {
            width: 12,
            height: 4
        }
    );
    assert_eq!(
        answer(&heard, WindowReply::default(), ' '),
        WindowEventKind::Draw {
            width: 12,
            height: 4,
            graphics: Graphics::default(),
            screen: None,
        }
    );
}

#[test]
fn the_program_closing_the_window_tells_the_plugin() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let heard = opened(&mut app);
    let _ = answer(&heard, WindowReply::default(), ' ');
    let _ = answer(&heard, WindowReply::default(), ' ');
    app.close_window();
    assert!(matches!(heard.try_recv(), Ok(WindowMessage::Close)));
}

#[test]
fn a_file_opened_for_a_plugin_tells_its_end_and_whether_it_was_saved() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("memo.txt");
    std::fs::write(&path, "a").unwrap();
    let mut app = app_in(temp.path());
    let (reply, ended) = channel();
    let request = OpenFileRequest {
        path: path.clone(),
        title: None,
        edit: false,
        code_page: None,
    };
    app.open_plugin_file(request, reply);
    assert!(matches!(app.screen, Screen::Viewer(_)));
    app.pump_plugin_window();
    assert!(ended.try_recv().is_err(), "still open");
    app.close_window();
    app.pump_plugin_window();
    assert_eq!(ended.try_recv().unwrap(), OpenFileEnd { saved: false });

    let (reply, ended) = channel();
    let request = OpenFileRequest {
        path: path.clone(),
        title: None,
        edit: true,
        code_page: None,
    };
    app.open_plugin_file(request, reply);
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&path, "changed").unwrap();
    let later = SystemTime::now() + Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(later)
        .unwrap();
    app.close_window();
    app.pump_plugin_window();
    assert_eq!(ended.try_recv().unwrap(), OpenFileEnd { saved: true });
}

#[test]
fn a_mouse_press_goes_to_the_plugin_at_its_cell() {
    use crate::app::console_input::{Mouse, MouseAction};
    use crate::platform::input::MouseButtons;
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let heard = opened(&mut app);
    let _ = answer(&heard, WindowReply::default(), ' ');
    let _ = answer(&heard, WindowReply::default(), ' ');
    let buttons = MouseButtons {
        left: true,
        right: false,
        middle: false,
    };
    app.handle_mouse(Mouse {
        column: 4,
        row: 2,
        buttons,
        pressed: buttons,
        action: MouseAction::Button,
        modifiers: KeyModifiers::NONE,
    });
    let WindowEventKind::Mouse(mouse) = answer(&heard, WindowReply::default(), ' ') else {
        panic!("no mouse event");
    };
    assert_eq!((mouse.x, mouse.y, mouse.left), (4, 2, true));
    assert_eq!(mouse.action, WindowAction::Press);
}

#[test]
fn the_keypads_grey_keys_have_fars_names() {
    use ratatui::crossterm::event::KeyEventState;
    let grey = |ch: char, modifiers: KeyModifiers| {
        let mut key = KeyEvent::new(KeyCode::Char(ch), modifiers);
        key.state = KeyEventState::KEYPAD;
        window_key_name(key)
    };
    assert_eq!(grey('+', KeyModifiers::NONE).as_deref(), Some("Add"));
    assert_eq!(grey('-', KeyModifiers::NONE).as_deref(), Some("Subtract"));
    assert_eq!(
        grey('*', KeyModifiers::CONTROL).as_deref(),
        Some("Ctrl+Multiply")
    );
    let typed = KeyEvent::new(KeyCode::Char('+'), KeyModifiers::NONE);
    assert_eq!(
        window_key_name(typed).as_deref(),
        Some("+"),
        "not the keypad's"
    );
}

#[test]
fn a_draw_tells_the_graphics_and_keeps_the_picture_with_its_frame() {
    use crate::plugin_host::plugin_window::{GRAPHICS_SIXEL, Picture, Pixels};
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.layout.width = 4;
    app.layout.height = 2;
    let graphics = Graphics {
        cell: (10, 20),
        found: GRAPHICS_SIXEL,
    };
    app.plugin_windows.graphics = graphics;
    let heard = opened(&mut app);
    let _ = answer(&heard, WindowReply::default(), ' ');
    let picture = Picture {
        at: (1, 0),
        cells: (1, 1),
        size: (1, 1),
        pixels: Pixels(vec![1, 2, 3, 4].into()),
        key: 9,
        protocol: 0,
    };
    let with_picture = WindowReply {
        picture: Some(picture.clone()),
        ..WindowReply::default()
    };
    assert_eq!(
        answer(&heard, with_picture, 'x'),
        WindowEventKind::Draw {
            width: 4,
            height: 2,
            graphics,
            screen: None,
        }
    );
    assert!(app.pump_plugin_window());
    assert_eq!(window(&app).picture, Some(picture));
    assert_eq!(window(&app).graphics, graphics);
}

/// U12b (the owner's friend: pictures as squares in Ubuntu's terminal): a terminal no variable names
/// that answers it draws sixel gets its pictures in sixel at the cell it told, whichever answer came
/// first; the windows opened after draw so. A protocol the environment named stays as it is.
#[test]
fn a_terminal_that_answers_sixel_gets_its_pictures_in_sixel() {
    use crate::platform::input::TerminalAnswers;
    use crate::plugin_host::plugin_window::{GRAPHICS_KITTY, GRAPHICS_NONE, GRAPHICS_SIXEL};
    let told = |sixel, cell| TerminalAnswers { sixel, cell };
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.plugin_windows.graphics = Graphics {
        cell: (10, 20),
        found: GRAPHICS_NONE,
    };
    assert!(
        !app.terminal_reported(told(false, Some((9, 18)))),
        "a cell alone draws nothing"
    );
    assert_eq!(app.plugin_windows.graphics.found, GRAPHICS_NONE);
    assert!(app.terminal_reported(told(true, Some((9, 18)))));
    let sixel = Graphics {
        cell: (9, 18),
        found: GRAPHICS_SIXEL,
    };
    assert_eq!(app.plugin_windows.graphics, sixel, "at the cell told");
    let _heard = opened(&mut app);
    assert_eq!(window(&app).graphics, sixel, "a window opened after");
    assert!(
        app.terminal_reported(told(true, Some((8, 16)))),
        "a later cell"
    );
    assert_eq!(app.plugin_windows.graphics.cell, (8, 16));

    let kitty = Graphics {
        cell: (7, 14),
        found: GRAPHICS_KITTY,
    };
    app.plugin_windows = PluginWindows::default();
    app.plugin_windows.graphics = kitty;
    assert!(!app.terminal_reported(told(true, None)));
    assert!(!app.terminal_reported(told(true, Some((9, 18)))));
    assert_eq!(app.plugin_windows.graphics, kitty, "the environment's kept");
}

/// The next event the plugin hears answered with `reply` as it is (a draw without its frame).
fn answer_bare(heard: &Receiver<WindowMessage>, reply: WindowReply) -> WindowEventKind {
    match heard.try_recv() {
        Ok(WindowMessage::Event { kind, reply: to }) => {
            to.send(reply).unwrap();
            kind
        }
        Ok(WindowMessage::Close) => panic!("closed"),
        Err(error) => panic!("nothing heard: {error}"),
    }
}

/// Review M1: a frame of the size before a resize is shown and the new size's asked.
#[test]
fn a_frame_of_the_old_size_asks_the_new_one() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.layout.width = 10;
    app.layout.height = 4;
    let heard = opened(&mut app);
    let _ = answer(&heard, WindowReply::default(), ' ');
    app.layout.width = 12;
    app.pump_plugin_window();
    let old = answer(&heard, WindowReply::default(), 'o');
    assert!(matches!(old, WindowEventKind::Draw { width: 10, .. }));
    let resize = answer(&heard, WindowReply::default(), ' ');
    assert!(matches!(resize, WindowEventKind::Resize { width: 12, .. }));
    assert!(heard.try_recv().is_err(), "no second draw while one is out");
    app.pump_plugin_window();
    assert_eq!(window(&app).frame.clone().unwrap().width, 10);
    let new = answer(&heard, WindowReply::default(), 'n');
    assert!(matches!(new, WindowEventKind::Draw { width: 12, .. }));
}

/// Review M2: a draw answered with no frame (one too large) still lets the next draw be asked.
#[test]
fn a_draw_answered_without_a_frame_lets_the_next_be_asked() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.layout.width = 10;
    app.layout.height = 4;
    let heard = opened(&mut app);
    let _ = answer(&heard, WindowReply::default(), ' ');
    let draw = answer_bare(&heard, WindowReply::default());
    assert!(matches!(draw, WindowEventKind::Draw { .. }));
    app.pump_plugin_window();
    assert!(window(&app).frame.is_none());
    app.handle_key(KeyEvent::new(KeyCode::F(5), KeyModifiers::NONE));
    let again = WindowReply {
        draw: true,
        ..WindowReply::default()
    };
    let _ = answer(&heard, again, ' ');
    app.pump_plugin_window();
    let next = answer(&heard, WindowReply::default(), 'x');
    assert!(matches!(next, WindowEventKind::Draw { .. }));
    app.pump_plugin_window();
    assert_eq!(window(&app).frame.clone().unwrap().cell(0, 0).ch, 'x');
}

/// Review I4: a key the plugin passes is the program's (Esc closes the window, another stays the
/// plugin's), and a plugin that keeps an answer past [`HUNG`] is left by Esc.
#[test]
fn a_passed_esc_closes_the_window_and_esc_leaves_a_hung_plugin() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    let heard = opened(&mut app);
    let _ = answer(&heard, WindowReply::default(), ' ');
    let _ = answer(&heard, WindowReply::default(), ' ');
    let pass = WindowReply {
        pass: true,
        ..WindowReply::default()
    };
    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    let _ = answer(&heard, pass.clone(), ' ');
    app.pump_plugin_window();
    assert!(
        matches!(app.screen, Screen::Plugin(_)),
        "x is no key of the program's"
    );
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let esc = answer(&heard, pass, ' ');
    assert!(matches!(esc, WindowEventKind::Key { ref name, .. } if name == "Esc"));
    app.pump_plugin_window();
    assert!(matches!(app.screen, Screen::Panels), "passed Esc: closed");
    assert!(matches!(heard.try_recv(), Ok(WindowMessage::Close)));

    let heard = opened(&mut app);
    let _ = answer(&heard, WindowReply::default(), ' ');
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(
        matches!(app.screen, Screen::Plugin(_)),
        "answered in time: the plugin's Esc"
    );
    let Screen::Plugin(window) = &mut app.screen else {
        panic!("no plugin window");
    };
    let Some(oldest) = window.pending.front_mut() else {
        panic!("nothing awaited");
    };
    oldest.since = Instant::now().checked_sub(HUNG).unwrap();
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(matches!(app.screen, Screen::Panels), "hung: Esc closes it");
}

/// Review I2: the plugin's title and code page are the editor's.
#[test]
fn a_plugins_file_has_its_title_and_code_page() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("memo.txt");
    std::fs::write(&path, "a").unwrap();
    let mut app = app_in(temp.path());
    let (reply, _ended) = channel();
    let request = OpenFileRequest {
        path: path.clone(),
        title: Some("NOTES of 3".to_string()),
        edit: true,
        code_page: Some(866),
    };
    app.open_plugin_file(request, reply);
    let Screen::Editor(editor) = &app.screen else {
        panic!("no editor");
    };
    assert_eq!(editor.plugin_bars.title.as_deref(), Some("NOTES of 3"));
    assert_eq!(editor.text.kept_page, Some(866));
    let (reply, _ended) = channel();
    let request = OpenFileRequest {
        path,
        title: Some("NOTES of 4".to_string()),
        edit: false,
        code_page: None,
    };
    app.open_plugin_file(request, reply);
    let Screen::Viewer(viewer) = &app.screen else {
        panic!("no viewer");
    };
    assert_eq!(viewer.title.as_deref(), Some("NOTES of 4"));
}

/// Review I3: the editor's question first leaves the plugin waiting for the editor it opens, or told
/// at once when none opens; M8: F6 from its viewer to the editor is the same file still open.
#[test]
fn a_question_first_waits_for_its_answer_and_f6_keeps_the_file_open() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("memo.txt");
    std::fs::write(&path, "a").unwrap();
    let mut app = app_in(temp.path());
    app.config.editor_settings.read_only_warn = true;
    let writable = std::fs::metadata(&path).unwrap().permissions();
    let mut permissions = writable.clone();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions).unwrap();
    let edit = |path: &std::path::Path| OpenFileRequest {
        path: path.to_path_buf(),
        title: None,
        edit: true,
        code_page: None,
    };
    let (reply, ended) = channel();
    app.open_plugin_file(edit(&path), reply);
    assert!(app.overlay.is_some(), "the read-only question");
    app.pump_plugin_window();
    assert!(ended.try_recv().is_err(), "waits for the answer");
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(matches!(app.screen, Screen::Editor(_)), "Yes: edited");
    app.pump_plugin_window();
    assert!(
        ended.try_recv().is_err(),
        "the editor it opened is waited for"
    );
    app.close_window();
    app.pump_plugin_window();
    assert_eq!(ended.try_recv().unwrap(), OpenFileEnd { saved: false });

    let (reply, ended) = channel();
    app.open_plugin_file(edit(&path), reply);
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.pump_plugin_window();
    assert_eq!(
        ended.try_recv().unwrap(),
        OpenFileEnd::default(),
        "No: at once"
    );
    std::fs::set_permissions(&path, writable).unwrap();

    let (reply, ended) = channel();
    let view = OpenFileRequest {
        edit: false,
        ..edit(&path)
    };
    app.open_plugin_file(view, reply);
    app.handle_key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    assert!(matches!(app.screen, Screen::Editor(_)), "F6: the editor");
    app.pump_plugin_window();
    assert!(ended.try_recv().is_err(), "the file still open");
    editor_read(&mut app);
    app.handle_key(KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE));
    assert!(
        matches!(app.screen, Screen::Viewer(_)),
        "F6 back: the viewer"
    );
    app.pump_plugin_window();
    assert!(ended.try_recv().is_err(), "the file still open, back");
    app.close_window();
    app.pump_plugin_window();
    assert!(ended.try_recv().is_ok());
}

/// The editor in front has read its file (its keys wait for that).
fn editor_read(app: &mut App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        app.tick();
        if let Screen::Editor(editor) = &mut app.screen {
            editor.text.room.set((40, 5));
            if editor.text.place().is_some() && !app.is_waiting() {
                return;
            }
        }
    }
    panic!("the editor did not read its file");
}

#[path = "plugin_window_more_tests.rs"]
mod more;
