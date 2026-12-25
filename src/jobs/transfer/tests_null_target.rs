//! FAR's copy to `nul` through the real engine: every file read, nothing written or removed, the
//! progress counting what was read, the cancel stopping it.

use std::fs;

use super::tests::{Script, names, request};
use super::*;
use crate::platform::files::NULL_DEVICE;

/// A folder with files and a folder in it, and a file beside: the sources, and the bytes in them.
fn tree(root: &std::path::Path) -> (Vec<std::path::PathBuf>, u64) {
    let folder = root.join("folder");
    fs::create_dir_all(folder.join("inner")).unwrap();
    fs::write(folder.join("a.txt"), "aaaa").unwrap();
    fs::write(
        folder.join("inner").join("b.bin"),
        vec![7u8; 3 * 1024 * 1024],
    )
    .unwrap();
    fs::write(folder.join("empty"), "").unwrap();
    fs::write(root.join("c.txt"), "cc").unwrap();
    (vec![folder, root.join("c.txt")], 4 + 3 * 1024 * 1024 + 2)
}

fn to_nul(sources: &[std::path::PathBuf], move_: bool) -> Request {
    let mut request = request(
        sources,
        std::path::Path::new(NULL_DEVICE),
        move_,
        Existing::Ask,
    );
    request.target_is = TargetIs::Nul;
    request
}

/// Every file read (the bytes and files counted), nothing made, nothing taken away - a move too.
#[test]
fn every_file_is_read_and_nothing_is_written_or_removed() {
    for move_ in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let (sources, bytes) = tree(temp.path());
        let mut host = Script::default();
        let report = run(&to_nul(&sources, move_), &mut host);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert!(host.asked.is_empty(), "{:?}", host.asked);
        assert_eq!(host.progress.files_done, 4, "move {move_}");
        assert_eq!(host.progress.bytes_done, bytes, "move {move_}");
        assert_eq!(names(temp.path()), ["c.txt", "folder"]);
        assert_eq!(
            names(&temp.path().join("folder")),
            ["a.txt", "empty", "inner"]
        );
        assert_eq!(
            fs::read(temp.path().join("folder").join("a.txt")).unwrap(),
            b"aaaa"
        );
    }
}

/// The task's cancel stops the reading: what came after is not read.
#[test]
fn the_cancel_stops_the_reading() {
    let temp = tempfile::tempdir().unwrap();
    let (sources, _) = tree(temp.path());
    let mut host = Script {
        cancel_at: Some(0),
        ..Script::default()
    };
    let report = run(&to_nul(&sources, false), &mut host);
    assert!(report.cancelled);
    assert!(host.progress.files_done < 4, "{}", host.progress.files_done);
}
