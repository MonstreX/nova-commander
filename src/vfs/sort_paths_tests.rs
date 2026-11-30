//! A provider's whole paths sorted and split as FAR's `list_less` and `name_ext` do: names only while
//! the view shows names only (`IgnorePaths`), a dot in a folder never an extension's.

use super::*;

fn file(name: &str) -> Entry {
    Entry {
        name: name.to_string(),
        ..Entry::default()
    }
}

fn names(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.name.as_str()).collect()
}

/// A whole path a plugin gives, written `/a/b`: Windows' `C:\a\b`; elsewhere its `/` as the host shows
/// it, the stand-in (`vfs::SLASH_STAND_IN`).
fn whole(path: &str) -> String {
    if cfg!(windows) {
        format!("C:{}", path.replace('/', "\\"))
    } else {
        path.replace('/', &crate::vfs::SLASH_STAND_IN.to_string())
    }
}

#[test]
fn whole_paths_sort_by_their_names_only_while_the_view_shows_names_only() {
    let (ba, ac, zb) = (whole("/b/a.txt"), whole("/a/c.txt"), whole("/z/b.txt"));
    let mut entries = vec![file(&ba), file(&ac), file(&zb)];
    let mut order = SortOrder::default();
    sort_entries(&mut entries, &order, |_| false);
    assert_eq!(names(&entries), [&ac, &ba, &zb], "whole paths");
    order.names_only = true;
    sort_entries(&mut entries, &order, |_| false);
    assert_eq!(names(&entries), [&ba, &zb, &ac], "names only");
    order.mode = SortMode::NameOnly;
    sort_entries(&mut entries, &order, |_| false);
    assert_eq!(names(&entries), [&ba, &zb, &ac]);
}

#[test]
fn a_dot_in_a_folder_is_no_extension() {
    let (folder, file_txt) = (whole("/a.b/file"), whole("/a.b/file.txt"));
    assert_eq!(split_extension(&folder), (folder.as_str(), ""));
    assert_eq!(
        split_extension(&file_txt),
        (&file_txt[..file_txt.len() - 4], ".txt")
    );
    assert_eq!(split_extension("a/b.c/d"), ("a/b.c/d", ""));
    assert_eq!(split_extension("name.tar.gz"), ("name.tar", ".gz"));
    assert_eq!(split_extension(".gitignore"), ("", ".gitignore"));
    let in_folder = whole("/x.y/z");
    assert_eq!(name_ext(&file(&in_folder)), (in_folder.as_str(), ""));
}
