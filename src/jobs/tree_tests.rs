//! The folders of a tree laid out as FAR's `FillLastData`.

use super::*;

/// The tree's root as this system writes one: `R:\`, `/r`.
fn root() -> PathBuf {
    PathBuf::from(if cfg!(windows) { "R:\\" } else { "/r" })
}

/// A folder under [`root`], written `a/b`.
fn at(folder: &str) -> PathBuf {
    folder.split('/').fold(root(), |path, name| path.join(name))
}

#[test]
fn the_lines_know_which_folder_is_the_last_of_its_parent() {
    let folders = ["d", "a/c", "a", "a/b", "a/b"].map(at);
    let shown: Vec<(PathBuf, usize, Vec<bool>)> = (make_items(&root(), folders.to_vec()).iter())
        .map(|item| (item.path.clone(), item.depth, item.last.clone()))
        .collect();
    assert_eq!(
        shown,
        [
            (root(), 0, vec![]),
            (at("a"), 1, vec![false]),
            (at("a/b"), 2, vec![false, false]),
            (at("a/c"), 2, vec![false, true]),
            (at("d"), 1, vec![true]),
        ],
        "each once, a folder before what is in it"
    );
}

/// Where names differ by case, two folders so written are two: `A` before `a` (far2l's tie break).
#[cfg(unix)]
#[test]
fn folders_differing_by_case_are_two_and_numbers_written_apart_stay_apart() {
    let folders = ["a/x", "A/y", "a", "A", "01", "1"].map(at);
    let items = make_items(&root(), folders.to_vec());
    let paths: Vec<PathBuf> = items.iter().skip(1).map(|item| item.path.clone()).collect();
    assert_eq!(paths, ["01", "1", "A", "A/y", "a", "a/x"].map(at));
}

#[cfg(windows)]
#[test]
fn one_folder_in_two_cases_is_one_and_numbers_written_apart_stay_apart() {
    let root = Path::new("R:\\");
    let folders = ["R:\\a\\x", "R:\\A\\y", "R:\\a", "R:\\A", "R:\\01", "R:\\1"].map(PathBuf::from);
    let items = make_items(root, folders.to_vec());
    let paths: Vec<String> = (items.iter().skip(1))
        .map(|item| item.path.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        paths,
        ["R:\\01", "R:\\1", "R:\\a", "R:\\a\\x", "R:\\A\\y"],
        "FAR's tree keeps names whatever their case once; the first given stays"
    );
    assert_eq!(items[3].last, [true]);
    assert_eq!(items[4].last, [true, false]);
    assert_eq!(items[5].last, [true, true]);
}

#[test]
fn every_folder_under_one_is_found_for_the_files() {
    let temp = tempfile::tempdir().unwrap();
    for folder in ["a/b", "c"] {
        std::fs::create_dir_all(temp.path().join(folder)).unwrap();
    }
    std::fs::write(temp.path().join("file.txt"), "x").unwrap();
    let mut found = folders_under(temp.path());
    found.sort();
    let a = temp.path().join("a");
    assert_eq!(found, [a.clone(), a.join("b"), temp.path().join("c")]);
}

#[test]
#[cfg(windows)]
fn names_deeper_down_are_in_far_s_order_too() {
    let root = Path::new(r"R:\");
    let folders = [r"R:\b", r"R:\a\x10", r"R:\a\X2", r"R:\a", r"R:\a\x10\1"].map(PathBuf::from);
    let paths: Vec<String> = (make_items(root, folders.to_vec()).iter().skip(1))
        .map(|item| item.path.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        paths,
        [r"R:\a", r"R:\a\X2", r"R:\a\x10", r"R:\a\x10\1", r"R:\b"]
    );
}
