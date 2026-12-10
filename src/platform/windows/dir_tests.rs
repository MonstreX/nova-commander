//! A directory read in one pass: every entry with its sizes, times and link tag.
//! (Before the one pass these were the tests of `directory_details`, the extra pass beside `std::fs`; the
//! same checks now hold of the records the one pass gives, plus what `std::fs` gave before.)

use std::collections::HashMap;

use super::*;

/// The records of `dir` by name.
fn records(dir: &Path, cancel: bool) -> io::Result<HashMap<OsString, DirectoryRecord>> {
    let mut found = HashMap::new();
    read_directory(dir, &AtomicBool::new(cancel), &mut |record| {
        found.insert(record.name.clone(), record);
    })?;
    Ok(found)
}

/// Windows' `C:\Documents and Settings` (a junction denying everyone its listing) stays denied to the
/// plain reading, which scans of trees use (FAR's `ScanTree`: `enum_files(.., false)`); only the
/// panel's reading goes to the folder it leads to (`vfs::local::read_denied`, review of U11g). The
/// test's own junction to its own folder, the deny set on the junction only.
#[test]
fn a_junction_that_denies_its_listing_stays_denied_to_the_plain_reading() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("Users");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("inside.txt"), "x").unwrap();
    let link = temp.path().join("Documents and Settings");
    let run = |program: &str, args: &[&std::ffi::OsStr]| {
        let status = std::process::Command::new(program)
            .args(args)
            .output()
            .unwrap()
            .status;
        assert!(status.success(), "{program} {args:?}");
    };
    run(
        "cmd",
        &[
            "/C".as_ref(),
            "mklink".as_ref(),
            "/J".as_ref(),
            link.as_ref(),
            target.as_ref(),
        ],
    );
    // Everyone (S-1-1-0) denied "list folder" on the junction itself (/L), as Windows sets it.
    run(
        "icacls",
        &[
            link.as_ref(),
            "/L".as_ref(),
            "/deny".as_ref(),
            "*S-1-1-0:(RD)".as_ref(),
        ],
    );
    assert_eq!(
        DirectoryHandle::open(&link).err().map(|e| e.kind()),
        Some(io::ErrorKind::PermissionDenied),
        "the junction's own listing is denied"
    );

    let plain = records(&link, false);
    let backup = super::super::owner::Privilege::enable("SeBackupPrivilege").is_some();
    if backup {
        // An administrator's process (CI's) reads past the deny with the backup privilege, as FAR's
        // elevation does for an administrator; the real path is not what read it.
        assert!(plain.is_ok(), "{plain:?}");
    } else {
        assert_eq!(
            plain.err().map(|e| e.kind()),
            Some(io::ErrorKind::PermissionDenied),
            "not resolved here"
        );
    }
    let missing = temp.path().join("none");
    assert_eq!(
        records(&missing, false).err().map(|e| e.kind()),
        Some(io::ErrorKind::NotFound)
    );
}

#[test]
fn reports_allocated_sizes_of_files_and_folders() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("big.bin"), vec![7u8; 100_000]).unwrap();
    std::fs::write(temp.path().join("файл.txt"), b"x").unwrap();
    std::fs::create_dir(temp.path().join("sub")).unwrap();

    let sizes = records(temp.path(), false).unwrap();

    assert_eq!(sizes.len(), 3, "{sizes:?}");
    let big = &sizes[&OsString::from("big.bin")];
    assert!(big.allocated.is_some_and(|allocated| allocated >= 100_000));
    assert!(big.changed.is_some_and(|time| time.elapsed().is_ok()));
    assert!(sizes.contains_key(&OsString::from("файл.txt")));
    assert!(!sizes.contains_key(&OsString::from("..")));
}

#[test]
fn reports_what_std_reported_of_each_entry() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("big.bin"), vec![7u8; 100_000]).unwrap();
    std::fs::create_dir(temp.path().join("sub")).unwrap();

    let found = records(temp.path(), false).unwrap();

    for (name, record) in &found {
        let metadata = std::fs::symlink_metadata(temp.path().join(name)).unwrap();
        assert_eq!(
            record.attributes.is_directory(),
            metadata.is_dir(),
            "{name:?}"
        );
        if !metadata.is_dir() {
            assert_eq!(record.size, metadata.len(), "{name:?}");
        }
        assert_eq!(record.modified, metadata.modified().ok(), "{name:?}");
        assert_eq!(record.created, metadata.created().ok(), "{name:?}");
    }
}

#[test]
fn reports_the_tags_of_links() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("target")).unwrap();
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J", "junction", "target"])
        .current_dir(temp.path())
        .output()
        .unwrap()
        .status;
    assert!(status.success());

    let details = records(temp.path(), false).unwrap();

    assert_eq!(
        details[&OsString::from("junction")].link,
        Some(LinkKind::Junction)
    );
    assert_eq!(details[&OsString::from("target")].link, None);
}

#[test]
fn many_entries_span_several_buffers() {
    let temp = tempfile::tempdir().unwrap();
    for index in 0..1500 {
        let name = format!("a-rather-long-file-name-to-fill-the-buffer-{index:04}.txt");
        std::fs::write(temp.path().join(name), b"").unwrap();
    }
    assert_eq!(records(temp.path(), false).unwrap().len(), 1500);
}

#[test]
fn a_set_cancel_stops_the_pass() {
    let temp = tempfile::tempdir().unwrap();
    let error = records(temp.path(), true).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
}

#[test]
fn a_missing_directory_is_an_error() {
    let temp = tempfile::tempdir().unwrap();
    assert!(records(&temp.path().join("missing"), false).is_err());
}
