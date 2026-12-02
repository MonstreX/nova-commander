use super::*;

/// Half of the second of four files read.
fn halfway() -> Progress {
    let mut progress = Progress::new("SHA-256", 4, 4000);
    progress.next_file(1, "dir/file.bin", 1000);
    assert!(progress.read(250), "the first drawing at once");
    assert!(!progress.read(250), "not again so soon");
    progress
}

#[test]
fn a_restarted_file_counts_from_its_start_and_a_skipped_one_as_done() {
    let mut progress = halfway();
    progress.restart_file();
    assert_eq!((progress.done, progress.file_done), (0, 0), "Retry");
    progress.skip(100);
    assert_eq!(progress.done, 100);
}

#[test]
fn the_window_tells_the_file_its_bar_and_all() {
    let lines = halfway().lines();
    assert_eq!(lines.len(), 9);
    assert_eq!(lines[0], "Calculating hash (SHA-256)");
    assert_eq!(lines[1], "dir/file.bin");
    assert!(lines[2].ends_with("  50%"), "{}", lines[2]);
    assert_eq!(lines[3], "\u{1}");
    assert!(lines[4].starts_with("Files:") && lines[4].ends_with("2 / 4     "));
    assert!(lines[5].ends_with("500 / 4,000     "), "{}", lines[5]);
    assert!(lines[6].ends_with("  12%"), "{}", lines[6]);
    assert!(lines[8].starts_with("Time: 00:00:00"), "{}", lines[8]);
    for line in [&lines[2], &lines[4], &lines[5], &lines[6], &lines[8]] {
        assert_eq!(line.chars().count(), WIDTH, "{line}");
    }
}

#[test]
fn numbers_are_shown_as_far_shows_them() {
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(999), "999");
    assert_eq!(grouped(1_234_567), "1,234,567");
    assert_eq!(short_size(1000), "1000");
    assert_eq!(short_size(1536), "1.5 K");
    assert_eq!(short_size(5 * 1024 * 1024), "5.0 M");
    assert_eq!(duration(Duration::from_secs(3723)), "01:02:03");
    assert_eq!(percent(1, 0), 0);
    assert_eq!(percent(5, 4), 100);
    assert_eq!(bar(0).chars().filter(|ch| *ch == '\u{2588}').count(), 0);
    assert_eq!(
        bar(100).chars().filter(|ch| *ch == '\u{2588}').count(),
        WIDTH - 5
    );
    assert_eq!(joined("a", "b", 0).chars().count(), WIDTH);
}
