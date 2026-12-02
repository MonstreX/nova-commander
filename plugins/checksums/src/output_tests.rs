use std::path::{MAIN_SEPARATOR, PathBuf};

use super::*;
use crate::algorithm::Algorithm;
use crate::list::HEADER;

const MD5: &str = "900150983cd24fb0d6963f7d28e17f72";

fn entry(name: &str) -> Entry {
    Entry {
        name: name.to_string(),
        sum: MD5.to_string(),
        algorithm: Algorithm::Md5,
    }
}

fn plain(text: &str) -> Option<Vec<u8>> {
    Some(text.as_bytes().to_vec())
}

fn done(count: usize) -> (usize, Vec<PathBuf>) {
    (count, Vec::new())
}

#[test]
fn the_three_ways_save_where_integrity_checker_does() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let sep = MAIN_SEPARATOR;
    std::fs::create_dir_all(root.join("dir")).unwrap();
    let entries = [entry("a.txt"), entry(&format!("dir{sep}b.txt"))];

    let one = root.join("all.md5");
    assert_eq!(write_lists(&single(&one, &entries), &plain), done(1));
    let text = std::fs::read_to_string(&one).unwrap();
    assert_eq!(
        text,
        format!("{HEADER}\n\n{MD5} *a.txt\n{MD5} *dir{sep}b.txt\n")
    );

    assert_eq!(write_lists(&separate(root, &entries), &plain), done(2));
    let beside = std::fs::read_to_string(root.join("dir").join("b.txt.md5")).unwrap();
    assert_eq!(beside, format!("{HEADER}\n\n{MD5} *b.txt\n"), "bare");
    assert!(root.join("a.txt.md5").is_file());

    let lists = folders(root, &entries);
    assert_eq!(lists.len(), 2);
    assert_eq!(write_lists(&lists, &plain), done(2));
    let inner = std::fs::read_to_string(root.join("dir").join("hashlist.md5")).unwrap();
    assert_eq!(inner, format!("{HEADER}\n\n{MD5} *b.txt\n"));
    assert!(root.join("hashlist.md5").is_file());
}

#[test]
fn a_list_is_put_in_place_whole_and_a_failure_counted() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("list.md5");
    std::fs::write(&path, b"old").unwrap();
    write_whole(&path, b"new").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    let names: Vec<String> = std::fs::read_dir(temp.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["list.md5"], "no temporary file left");
    let nowhere = temp.path().join("none").join("list.md5");
    assert_eq!(
        write_lists(&single(&nowhere, &[entry("a")]), &plain),
        (0, vec![nowhere.clone()])
    );
    let unencoded = temp.path().join("page.md5");
    let lists = single(&unencoded, &[entry("a")]);
    assert_eq!(write_lists(&lists, &|_| None), (0, vec![unencoded.clone()]));
    assert!(
        !unencoded.exists(),
        "a text the page cannot take is not written"
    );
    assert!(can_create(&temp.path().join("new.md5")));
    assert!(!temp.path().join("new.md5").exists(), "tried, then gone");
    assert!(!can_create(&path), "it is there");
    assert!(!can_create(&nowhere));
}
