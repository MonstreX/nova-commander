use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::*;
use crate::vfs::VfsPath;

/// Seconds after 2026-01-01 as a write time.
fn at(seconds: f64) -> Option<SystemTime> {
    Some(UNIX_EPOCH + Duration::from_secs(1_767_225_600) + Duration::from_secs_f64(seconds))
}

fn file(name: &str, size: u64, seconds: f64) -> Entry {
    Entry {
        name: name.into(),
        size,
        modified: at(seconds),
        ..Entry::default()
    }
}

fn folder(name: &str, seconds: f64) -> Entry {
    Entry {
        name: name.into(),
        is_dir: true,
        modified: at(seconds),
        ..Entry::default()
    }
}

/// A panel of a disk's folder (`local`) or of a plugin's, showing `entries`.
fn panel_of(local: bool, entries: Vec<Entry>) -> Panel {
    let mut panel = Panel::new(VfsPath::parse("nosuch://host/"));
    if local {
        panel.path = VfsPath::local(std::env::temp_dir());
    }
    panel.entries = entries;
    panel.entries_changed();
    panel
}

fn marked(panel: &Panel) -> Vec<&str> {
    (panel.entries.iter())
        .filter(|entry| panel.selected.contains(&entry.name))
        .map(|entry| entry.name.as_str())
        .collect()
}

#[test]
fn what_is_on_one_side_only_or_newer_stays_marked() {
    let mut left = panel_of(
        true,
        vec![
            Entry::parent(),
            folder("src", 1.0),
            file("same.txt", 5, 10.0),
            file("newer.txt", 5, 20.0),
            file("older.txt", 5, 10.0),
            file("resized.txt", 5, 10.0),
            file("only-left.txt", 1, 10.0),
        ],
    );
    let mut right = panel_of(
        true,
        vec![
            Entry::parent(),
            folder("src", 9.0),
            file("same.txt", 5, 10.0),
            file("newer.txt", 5, 10.0),
            file("older.txt", 5, 20.0),
            file("resized.txt", 6, 10.0),
            file("only-right.txt", 1, 10.0),
        ],
    );
    left.selected.insert("src".to_string());

    left.compare_with(&mut right, false);

    assert_eq!(
        marked(&left),
        ["newer.txt", "resized.txt", "only-left.txt"],
        "a folder marked before is not any more"
    );
    assert_eq!(
        marked(&right),
        ["older.txt", "resized.txt", "only-right.txt"]
    );
}

#[test]
fn names_are_compared_as_the_system_compares_them() {
    let mut left = panel_of(true, vec![file("Read.ME", 5, 10.0)]);
    let mut right = panel_of(true, vec![file("read.me", 5, 10.0)]);
    left.compare_with(&mut right, false);
    if NAMES_DIFFER_BY_CASE {
        // far2l's "Case sensitive compare/select", on as it starts.
        assert_eq!(
            (marked(&left), marked(&right)),
            (vec!["Read.ME"], vec!["read.me"])
        );
    } else {
        assert!(
            marked(&left).is_empty() && marked(&right).is_empty(),
            "FAR: case aside"
        );
    }
}

#[test]
fn a_folder_and_a_file_of_one_name_are_compared_on_linux_only() {
    let mut left = panel_of(true, vec![folder("data", 30.0)]);
    let mut right = panel_of(true, vec![file("data", 0, 10.0)]);
    left.compare_with(&mut right, false);
    assert!(marked(&left).is_empty(), "a folder is never marked");
    if NAMES_DIFFER_BY_CASE {
        assert!(
            marked(&right).is_empty(),
            "far2l: the newer folder unmarks the file"
        );
    } else {
        assert_eq!(marked(&right), ["data"], "FAR: files against files only");
    }
}

#[test]
fn fat_times_take_two_seconds_up_or_one_down_as_the_same() {
    let compared = |one: f64, two: f64, fat: bool| {
        let mut left = panel_of(true, vec![file("a", 1, one)]);
        let mut right = panel_of(true, vec![file("a", 1, two)]);
        left.compare_with(&mut right, fat);
        (marked(&left).len(), marked(&right).len())
    };
    // 10.5 s and 11 s: the same even second rounded up (12), not the same whole second.
    assert_eq!(compared(10.5, 11.0, true), (0, 0));
    assert_eq!(compared(10.5, 11.0, false), (0, 1));
    // 13 s and 13.9 s: the same whole second, and the same even one up (14).
    assert_eq!(compared(13.0, 13.9, true), (0, 0));
    // 11.9 s and 12.1 s: neither (12 and 14 up, 11 and 12 down).
    assert_eq!(compared(11.9, 12.1, true), (0, 1));
    assert_eq!(compared(12.1, 11.9, true), (1, 0));
}

#[test]
fn times_are_compared_in_hundreds_of_nanoseconds() {
    let base = at(10.0).unwrap();
    assert_eq!(
        filetime(Some(base + Duration::from_nanos(50))),
        filetime(Some(base))
    );
    assert_ne!(
        filetime(Some(base + Duration::from_nanos(100))),
        filetime(Some(base))
    );
    assert_eq!(filetime(Some(UNIX_EPOCH)), Some(FILETIME_TO_UNIX));
    // Windows keeps a time in these steps itself: whole ones only on both systems.
    assert_eq!(
        filetime(Some(UNIX_EPOCH - Duration::from_nanos(300))),
        Some(FILETIME_TO_UNIX - 3),
        "before 1970"
    );
    let unknown = Entry::default();
    assert_eq!(written(&unknown, &file("a", 0, 1.0), false), Ordering::Less);
}

#[test]
fn a_name_with_a_path_is_compared_by_its_last_part() {
    let mut left = panel_of(false, vec![file("dir/one.txt", 5, 10.0)]);
    let mut right = panel_of(true, vec![file("one.txt", 5, 10.0)]);
    left.compare_with(&mut right, false);
    assert!(marked(&left).is_empty() && marked(&right).is_empty());
}

/// A plugin's panel may list a name twice: each is compared (FAR breaks off only on a disk's).
#[test]
fn every_entry_of_a_plugins_panel_is_looked_at() {
    let mut left = panel_of(true, vec![file("x", 5, 10.0), file("y", 5, 10.0)]);
    let mut right = panel_of(false, vec![file("x", 5, 10.0), file("y", 5, 30.0)]);
    left.compare_with(&mut right, false);
    assert!(marked(&left).is_empty());
    assert_eq!(marked(&right), ["y"]);
}
