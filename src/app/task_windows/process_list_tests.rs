use super::*;

fn row(pid: u32, name: &str, age_s: u64, rss_kb: u64, load: Option<f64>) -> Row {
    Row {
        facts: ProcessFacts {
            pid,
            name: name.to_string(),
            user: "user".to_string(),
            age_s,
            rss_kb,
            ..ProcessFacts::default()
        },
        load,
    }
}

fn pids(rows: &[Row]) -> Vec<u32> {
    rows.iter().map(|row| row.facts.pid).collect()
}

/// far2l's `FormatWallTime`.
#[test]
fn the_age_is_hours_minutes_seconds_then_days() {
    assert_eq!(wall_time(0), "00:00.00");
    assert_eq!(wall_time(3 * 3600 + 25 * 60 + 7), "03:25.07");
    assert_eq!(wall_time(98 * 3600 + 59 * 60 + 59), "98:59.59");
    assert_eq!(wall_time(99 * 3600), "d04.1250");
    assert_eq!(wall_time(150 * 86_400), "d150.000");
    assert_eq!(wall_time(1500 * 86_400), "d1500.00");
    for seconds in [99 * 3600, 150 * 86_400, 1500 * 86_400] {
        assert_eq!(wall_time(seconds).chars().count(), 8, "{seconds}");
    }
}

/// far2l's load column: seven characters, the placeholder before a second reading.
#[test]
fn the_load_takes_seven_characters() {
    assert_eq!(load_text(None), "  ??.?%");
    assert_eq!(load_text(Some(0.0)), "  0.00%");
    assert_eq!(load_text(Some(9.0)), "  9.00%");
    assert_eq!(load_text(Some(42.26)), "  42.3%");
    assert_eq!(load_text(Some(250.9)), "   250%");
    assert_eq!(load_text(Some(123_456_789.0)), "1234567");
}

/// far2l's line: `│` between the columns, the user and the name cut to their widths.
#[test]
fn a_process_is_one_line_of_columns() {
    let mut shown = row(
        4242,
        "a-very-long-process-name",
        65,
        3 * 1024 + 5,
        Some(1.5),
    );
    shown.facts.user = "someone-with-a-long-name".to_string();
    assert_eq!(
        line(&shown),
        "00:01.05 │     4242 │ someone-with │ a-very-long-proc │   1.50% │        3 Mb"
    );
    assert_eq!(
        title(true, 'T'),
        "Task list (Time, PID, User, Name, CPU, RSS), AutoRefresh: on, Sort: T"
    );
    assert!(title(false, 'n').ends_with("AutoRefresh: off, Sort: n"));
}

/// far2l's orders; each letter's other case the other way (names: `n` backwards).
#[test]
fn each_sort_key_orders_as_far2l() {
    let all = vec![
        row(3, "b", 10, 300, Some(5.0)),
        row(1, "c", 30, 100, None),
        row(2, "a", 20, 200, Some(50.0)),
    ];
    for (key, expected) in [
        ('T', [1, 2, 3]),
        ('t', [3, 2, 1]),
        ('n', [1, 3, 2]),
        ('N', [2, 3, 1]),
        ('i', [1, 2, 3]),
        ('I', [3, 2, 1]),
        ('C', [2, 3, 1]),
        ('c', [1, 3, 2]),
        ('M', [3, 2, 1]),
        ('m', [1, 2, 3]),
    ] {
        let mut rows = all.clone();
        sort_rows(&mut rows, key);
        assert_eq!(pids(&rows), expected, "{key}");
    }
}

/// The load is the processor time used since the reading before over the time between them.
#[test]
fn the_load_comes_from_two_readings() {
    let facts = |pid: u32, cpu_ms: u64| ProcessFacts {
        pid,
        cpu_ms,
        ..ProcessFacts::default()
    };
    let mut list = ProcessList::default();
    let start = Instant::now();
    list.take(vec![facts(1, 1000), facts(2, 500)], start);
    assert!(
        list.rows.iter().all(|row| row.load.is_none()),
        "first reading"
    );
    assert!(list.due.is_some_and(|due| due == start + REFRESH));
    list.take(
        vec![facts(1, 1250), facts(3, 10)],
        start + Duration::from_millis(500),
    );
    let load = |pid: u32| {
        (list.rows.iter())
            .find(|row| row.facts.pid == pid)
            .unwrap()
            .load
    };
    assert_eq!(load(1), Some(50.0), "250 ms in 500 ms");
    assert_eq!(load(3), None, "new");
    assert!(!list.before.contains_key(&2), "the ended one forgotten");
    list.auto = false;
    list.take(vec![facts(1, 1250)], start + Duration::from_secs(1));
    assert_eq!(list.due, None, "autorefresh off");
}

/// far2l's `keep`: the last line first, Home's first, the process chosen (its line when gone).
#[test]
fn the_cursor_keeps_its_place_across_readings() {
    let mut list = ProcessList {
        rows: vec![
            row(5, "a", 3, 0, None),
            row(6, "b", 2, 0, None),
            row(7, "c", 1, 0, None),
        ],
        ..ProcessList::default()
    };
    assert_eq!(list.position(None), 2, "the last line at first");
    list.keep = Keep::Top;
    assert_eq!(list.position(Some((7, 2))), 0);
    list.keep = Keep::Chosen;
    assert_eq!(list.position(Some((6, 0))), 1, "its process");
    assert_eq!(list.position(Some((99, 1))), 1, "gone: its line");
    assert_eq!(list.position(Some((99, 10))), 2, "past the end: the last");
    assert_eq!(list.chosen(1), Some((6, 1)));
    assert_eq!(list.chosen(9), None);
}

/// far2l's menu: its title and keys below, every process a line.
#[test]
fn the_menu_shows_the_rows() {
    let list = Box::new(ProcessList {
        rows: vec![row(5, "R&D", 3, 0, None), row(6, "b", 2, 0, None)],
        ..ProcessList::default()
    });
    let shown = menu(list, 1, 30);
    assert!(shown.title.starts_with("Task list (Time, PID"));
    assert_eq!(shown.bottom, BOTTOM);
    assert_eq!(shown.lines.len(), 2);
    assert!(
        shown.lines[0].text.contains("R&&D"),
        "`&` kept as it is (drawn single): {}",
        shown.lines[0].text
    );
    assert_eq!(shown.selected, 1);
    assert_eq!(shown.max_height, Some(25));
    assert!(shown.processes.is_some());
}

#[cfg(target_os = "linux")]
mod linux {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use super::*;
    use crate::app::fileops::tests::app_in;

    fn app() -> (tempfile::TempDir, App) {
        let temp = tempfile::tempdir().unwrap();
        let app = app_in(temp.path());
        (temp, app)
    }

    fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
        app.handle_key(KeyEvent::new(code, modifiers));
        app.tick();
    }

    fn list_of(app: &App) -> Option<(&PluginMenu, &ProcessList)> {
        match &app.overlay {
            Some(Overlay::PluginMenu(menu)) => {
                menu.processes.as_deref().map(|list| (&**menu, list))
            }
            _ => None,
        }
    }

    fn select(app: &mut App, pid: u32) {
        let Some(Overlay::PluginMenu(menu)) = &mut app.overlay else {
            panic!("no list");
        };
        let at = (menu.processes.as_ref().unwrap().rows.iter())
            .position(|row| row.facts.pid == pid)
            .expect("listed");
        menu.selected = at;
    }

    /// Ctrl+W: far2l's list of this system's processes, this one among them, the cursor on the last.
    #[test]
    fn ctrl_w_lists_the_processes() {
        let (_temp, mut app) = app();
        press(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL);
        let (menu, list) = list_of(&app).expect("the list");
        assert!(
            menu.title.contains("AutoRefresh: on, Sort: T"),
            "{}",
            menu.title
        );
        assert!(
            list.rows
                .iter()
                .any(|row| row.facts.pid == std::process::id())
        );
        assert_eq!(menu.selected, menu.lines.len() - 1);
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        assert!(app.overlay.is_none());
    }

    /// A sort letter and Ctrl+R read the list again with their title; the autorefresh comes on its own.
    #[test]
    fn sort_keys_ctrl_r_and_the_second_reading() {
        let (_temp, mut app) = app();
        app.execute(crate::app::Command::TaskList);
        press(&mut app, KeyCode::Char('i'), KeyModifiers::NONE);
        let (menu, list) = list_of(&app).expect("the list");
        assert!(menu.title.ends_with("Sort: i"));
        let numbers = pids(&list.rows);
        assert!(numbers.windows(2).all(|pair| pair[0] <= pair[1]), "by PID");
        press(&mut app, KeyCode::Char('M'), KeyModifiers::SHIFT);
        assert!(list_of(&app).unwrap().0.title.ends_with("Sort: M"));
        press(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
        let (menu, list) = list_of(&app).unwrap();
        assert!(menu.title.contains("AutoRefresh: off"));
        assert_eq!(list.due, None);
        press(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
        let read_at = list_of(&app).unwrap().1.read_at;
        if let Some(Overlay::PluginMenu(menu)) = &mut app.overlay {
            menu.processes.as_mut().unwrap().due = Some(Instant::now());
        }
        app.tick();
        let (_, list) = list_of(&app).expect("still the list");
        assert_ne!(list.read_at, read_at, "read again");
        assert!(
            list.rows.iter().any(|row| row.load.is_some()),
            "loads after two readings"
        );
    }

    /// Del asks far2l's question for SIGTERM, Shift+Del for SIGKILL; Kill ends the child and the list comes
    /// back; Esc on the question brings it back too.
    #[test]
    fn del_and_shift_del_ask_and_end_the_process() {
        let (_temp, mut app) = app();
        for (modifiers, signal) in [
            (KeyModifiers::NONE, "SIGTERM"),
            (KeyModifiers::SHIFT, "SIGKILL"),
        ] {
            let mut child = std::process::Command::new("sleep")
                .arg("30")
                .spawn()
                .unwrap();
            app.execute(crate::app::Command::TaskList);
            select(&mut app, child.id());
            press(&mut app, KeyCode::Delete, modifiers);
            let Some(Overlay::Dialog(Dialog::Confirm {
                title,
                lines,
                buttons,
                ..
            })) = &app.overlay
            else {
                panic!("the question");
            };
            assert_eq!(title, &format!("Kill task ({signal}, pid: {})", child.id()));
            assert_eq!(
                lines,
                &[
                    "You will lose any unsaved information in this program",
                    "Do you wish to kill selected task?"
                ]
            );
            assert_eq!(buttons, &["Kill", "Cancel"]);
            press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
            assert!(!child.wait().unwrap().success(), "{signal}");
            assert!(list_of(&app).is_some(), "the list again");
            press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        }
        app.execute(crate::app::Command::TaskList);
        press(&mut app, KeyCode::Delete, KeyModifiers::NONE);
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        assert!(list_of(&app).is_some(), "Esc on the question: the list");
    }

    /// A process that cannot be ended is told (over far2l, which says nothing).
    #[test]
    fn a_failed_kill_is_told() {
        let (_temp, mut app) = app();
        app.end_process(u32::MAX, EndSignal::Kill);
        let Some(Overlay::Dialog(Dialog::Message { title, lines, .. })) = &app.overlay else {
            panic!("the failure told");
        };
        assert_eq!(title, "Kill task");
        assert_eq!(lines[0], "Cannot kill the specified task");
    }

    /// Enter: the active panel in the process's `/proc/PID` (far2l, Linux only).
    #[test]
    fn enter_goes_to_the_process_s_folder() {
        let (_temp, mut app) = app();
        app.execute(crate::app::Command::TaskList);
        let own = std::process::id();
        select(&mut app, own);
        press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
        assert!(app.overlay.is_none());
        let side = app.active;
        assert_eq!(
            app.panels[side.index()].path.as_local(),
            Some(std::path::Path::new(&format!("/proc/{own}")))
        );
    }
}
