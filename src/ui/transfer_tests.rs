use super::*;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

#[test]
fn bars_counters_and_stats_fill_fars_canvas() {
    assert_eq!(bar(0).chars().count(), CANVAS);
    assert!(bar(50).starts_with(&"█".repeat(30)) && bar(50).ends_with("  50%"));
    assert!(bar(100).ends_with(" 100%") && !bar(100).contains('░'));
    let files = counter("Files:", 3, 10, true);
    assert_eq!(files.chars().count(), CANVAS - 5);
    assert!(files.starts_with("Files: ") && files.ends_with("3 / 10"));
    let counting = counter("Files:", 3, 10, false);
    assert_eq!(counting.chars().count(), CANVAS - 5);
    assert!(counting.ends_with("3 / 10…"), "{counting}");
    assert_eq!(percent(5, 0), 100);
    assert_eq!(percent(1, 3), 33);
    let progress = Progress {
        bytes_done: 2 * 1024 * 1024,
        bytes_total: 4 * 1024 * 1024,
        totals_known: true,
        ..Progress::default()
    };
    let line = stats(&progress, Duration::from_secs(2));
    assert!(line.starts_with("Time: 00:00:02"), "{line}");
    assert!(line.contains("Remaining: 00:00:02"), "{line}");
    assert!(line.ends_with("1.0 MB/s"), "{line}");
    assert_eq!(line.chars().count(), CANVAS);
}

fn texts(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|row| match row {
            Row::Text(text) => text.clone(),
            Row::Separator(_) => "--".to_string(),
        })
        .collect()
}

#[test]
fn while_a_copy_is_read_back_the_dialog_says_so_and_the_bar_shows_that() {
    let progress = Progress {
        file_size: 100,
        file_done: 100,
        verified: Some(25),
        ..Progress::default()
    };
    let rows = texts(&lines(&progress, true, (Duration::ZERO, Duration::ZERO)));
    assert_eq!(rows[0], "Verifying the file");
    assert!(rows[4].ends_with("  25%"), "{}", rows[4]);
}

#[test]
fn a_bar_with_no_total_yet_moves_to_and_fro_in_its_own_room() {
    let at = |steps: u32| busy_position(3, BUSY_STEP * steps);
    let path: Vec<usize> = (0..8).map(at).collect();
    assert_eq!(path, [0, 1, 2, 3, 2, 1, 0, 1]);
    assert_eq!(busy_position(0, BUSY_STEP * 5), 0);

    let size = CANVAS - PERCENT_WIDTH;
    let room = size - BUSY_BLOCK;
    for steps in 0..u32::try_from(2 * room).unwrap() {
        let bar = busy_bar(BUSY_STEP * steps);
        assert_eq!(bar.chars().count(), CANVAS);
        assert_eq!(bar.matches('█').count(), BUSY_BLOCK, "{bar}");
        assert!(bar.ends_with("░     ") || bar.ends_with("█     "), "{bar}");
        assert!(!bar.contains('%'), "{bar}");
    }
    assert_ne!(busy_bar(BUSY_STEP), busy_bar(BUSY_STEP * 2), "it moves");
}

#[test]
fn the_total_bar_moves_while_counted_and_gives_a_percent_after() {
    let total_bar = |known| {
        let progress = Progress {
            bytes_done: 50,
            bytes_total: 100,
            totals_known: known,
            ..Progress::default()
        };
        let moment = BUSY_STEP * 4;
        let rows = texts(&lines(&progress, false, (Duration::ZERO, moment)));
        rows[8].clone()
    };
    assert_eq!(total_bar(false), busy_bar(BUSY_STEP * 4));
    assert!(total_bar(true).ends_with("  50%"), "{}", total_bar(true));
}

fn folder_count_screen(count: &FolderCount) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(100, 25)).unwrap();
    terminal
        .draw(|frame| draw_folder_count(frame, frame.area(), count))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..25)
        .map(|y| (0..100).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

/// FAR's `dirinfo_progress`: 76 by 9, the frame from (3, 1) to (72, 7), the items at column 5.
#[test]
fn the_folder_counts_window_is_fars_to_the_column() {
    let screen = folder_count_screen(&FolderCount {
        folder: "work".to_string(),
        items: 7,
        bytes: 12,
    });
    let (left, top) = (12, 8);
    let row = |y: usize| -> String { screen[top + y].chars().skip(left).take(76).collect() };
    let double = |line: &str| format!("   ║ {line:<66} ║   ");
    let top_edge: String = row(1).chars().skip(3).take(70).collect();
    assert!(
        top_edge.starts_with("╔═") && top_edge.ends_with("═╗"),
        "{top_edge}"
    );
    assert!(top_edge.contains(" View "), "{top_edge}");
    assert_eq!(top_edge.chars().count(), 70);
    assert_eq!(row(2), double("Scanning the folder"));
    assert_eq!(row(3), double("work"));
    assert_eq!(row(4), format!("   ╟{}╢   ", "─".repeat(68)));
    assert_eq!(row(5), double(&format!("Files: {:>54}", "7")));
    assert_eq!(row(6), double(&format!("Bytes: {:>54}", "12")));
    let bottom: String = row(7).chars().skip(3).take(70).collect();
    assert_eq!(bottom, format!("╚{}╝", "═".repeat(68)));
    assert_eq!(row(8).trim(), "");
}

#[test]
fn a_long_folder_name_is_cut_at_the_right_as_a_dialogs_text() {
    let lines = texts(&folder_count_lines(&FolderCount {
        folder: "x".repeat(CANVAS + 9),
        items: 0,
        bytes: 0,
    }));
    assert_eq!(lines[1], "x".repeat(CANVAS));
}

#[cfg(windows)]
#[test]
fn a_long_path_keeps_its_root_in_the_copy_and_its_start_in_the_delete_progress() {
    let long = format!(r"C:\{}\end.txt", "x".repeat(CANVAS));
    let progress = Progress {
        source: crate::vfs::VfsPath::local(&long),
        target: crate::vfs::VfsPath::local(r"D:\short"),
        ..Progress::default()
    };
    let rows = texts(&lines(&progress, false, (Duration::ZERO, Duration::ZERO)));
    let tail_room = CANVAS - 4;
    let tail: String = long
        .chars()
        .skip(long.chars().count() - tail_room)
        .collect();
    assert_eq!(rows[1], format!(r"C:\…{tail}"), "the root, then the end");
    assert_eq!(rows[3], r"D:\short");
    let deleting = DeleteProgress {
        current: long.clone(),
        ..DeleteProgress::default()
    };
    let rows = texts(&delete_lines(&deleting, Duration::ZERO));
    let start: String = long.chars().take(CANVAS - 1).collect();
    assert_eq!(rows[1], format!("{start}…"), "the end cut off");
}

#[test]
fn the_deleting_rows_count_and_show_the_total_bar_only_when_counted() {
    let mut progress = DeleteProgress {
        current: r"C:\work\old.txt".to_string(),
        done: 7,
        ..DeleteProgress::default()
    };
    let rows = texts(&delete_lines(&progress, Duration::ZERO));
    assert_eq!(
        rows[..3],
        ["Deleting the file or folder", r"C:\work\old.txt", "--"]
    );
    assert_eq!(rows.len(), 4, "no total bar without the totals");
    assert!(
        rows[3].starts_with("Files: ") && rows[3].ends_with(" 7"),
        "{}",
        rows[3]
    );

    progress.total = 14;
    let rows = texts(&delete_lines(&progress, Duration::ZERO));
    assert!(rows[3].ends_with("7 / 14…"), "still counting: {}", rows[3]);
    assert_eq!(
        rows[4],
        busy_bar(Duration::ZERO),
        "no percent of a growing total"
    );
    progress.totals_known = true;
    let rows = texts(&delete_lines(&progress, Duration::ZERO));
    assert!(rows[3].ends_with("7 / 14"), "{}", rows[3]);
    assert!(rows[4].ends_with("  50%"), "{}", rows[4]);
}
