//! far2l's "Smartly copy link or target file" (review of the Linux implementation D5), on symbolic links
//! in temporary folders: a link inside what is copied stays a link and leads to the copy, one leading
//! out of it is copied as what it leads to, one leading nowhere stays a link.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use super::link_contents::relative_path;
use super::tests::{Script, read, request};
use super::*;

fn smart(mut request: Request) -> Request {
    request.keep.smart_links = true;
    request
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).unwrap().is_symlink()
}

#[test]
fn links_inside_stay_links_to_the_copy_and_those_out_become_copies() {
    let temp = tempfile::tempdir().unwrap();
    let (project, outside, target) = (
        temp.path().join("project"),
        temp.path().join("shared"),
        temp.path().join("backup"),
    );
    fs::create_dir_all(project.join("data")).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::create_dir_all(&target).unwrap();
    fs::write(project.join("data").join("a.txt"), "a").unwrap();
    fs::write(outside.join("lib.txt"), "lib").unwrap();
    let full = fs::canonicalize(project.join("data")).unwrap();
    symlink(&full, project.join("full")).unwrap();
    symlink("data/a.txt", project.join("near")).unwrap();
    symlink("../shared/lib.txt", project.join("out")).unwrap();
    symlink("../shared", project.join("out-folder")).unwrap();
    symlink("gone.txt", project.join("broken")).unwrap();

    let report = run(
        &smart(request(&[project], &target, false, Existing::Ask)),
        &mut Script::default(),
    );

    assert_eq!(report, Report::default());
    let copy = target.join("project");
    assert!(is_link(&copy.join("full")), "inside: a link");
    assert_eq!(fs::read_link(copy.join("full")).unwrap(), Path::new("data"));
    assert_eq!(read(&copy.join("full").join("a.txt")), "a", "to the copy");
    assert_eq!(
        fs::read_link(copy.join("near")).unwrap(),
        Path::new("data/a.txt")
    );
    assert!(!is_link(&copy.join("out")), "out of it: a file of its own");
    assert_eq!(read(&copy.join("out")), "lib");
    assert!(!is_link(&copy.join("out-folder")), "a folder of its own");
    assert_eq!(read(&copy.join("out-folder").join("lib.txt")), "lib");
    assert!(is_link(&copy.join("broken")), "leading nowhere: as it is");
}

#[test]
fn a_link_copied_into_its_own_folder_stays_a_link() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("real.txt"), "r").unwrap();
    let real = fs::canonicalize(temp.path().join("real.txt")).unwrap();
    let link = temp.path().join("link");
    // What it leads to is not copied: elsewhere it would be copied as a file.
    symlink(&real, &link).unwrap();
    let report = run(
        &smart(request(
            &[link],
            &temp.path().join("twin"),
            false,
            Existing::Ask,
        )),
        &mut Script::default(),
    );
    assert!(report.failures.is_empty(), "{report:?}");
    assert_eq!(fs::read_link(temp.path().join("twin")).unwrap(), real);
}

#[test]
fn a_relative_path_climbs_to_the_common_folder() {
    let rel = |from: &str, to: &str| relative_path(Path::new(from), Path::new(to));
    assert_eq!(rel("/a/b", "/a/b/c"), Path::new("c"));
    assert_eq!(rel("/a/b/x", "/a/b/c/d"), Path::new("../c/d"));
    assert_eq!(rel("/a/b", "/a/b"), Path::new("."));
    assert_eq!(rel("/a/b/c", "/d"), Path::new("../../../d"));
}
