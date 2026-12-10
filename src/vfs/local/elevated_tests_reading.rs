//! The helper's reading of a folder (FAR's `enum_files` through its elevation): every record as the
//! program reads it itself, many frames of them for a large folder; a failure as its OS error.

use super::*;

/// Given a folder of files, folders and a junction, enough of them for several frames,
/// when the helper reads it, then the client gets every record as the program reads them itself.
#[test]
fn a_folder_read_by_the_helper_gives_every_record_as_read_here() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::create_dir(dir.join("inner")).unwrap();
    fs::write(dir.join("small.txt"), "x").unwrap();
    make_link(NewLink::Junction, &dir.join("inner"), &dir.join("link")).unwrap();
    // Long names, each record ~0.6 KB: several frames' worth.
    let long = "n".repeat(200);
    for index in 0..600 {
        fs::write(dir.join(format!("{long}{index:03}")), "").unwrap();
    }
    let mut here = Vec::new();
    files::read_directory(
        dir,
        &std::sync::atomic::AtomicBool::new(false),
        &mut |record| {
            here.push(format!("{record:?}"));
        },
    )
    .unwrap();
    let mut helper = Helper::start();

    let mut there = Vec::new();
    helper
        .client
        .read_directory(dir, &mut |record| there.push(format!("{record:?}")))
        .unwrap();

    assert_eq!(there.len(), 603);
    assert_eq!(there, here);
    helper.exit();
}

/// Given a folder that is not there, when the helper is asked to read it, then the client gets the
/// system's "not found" and the helper goes on serving.
#[test]
fn a_folder_the_helper_cannot_read_fails_with_its_os_error() {
    let temp = tempfile::tempdir().unwrap();
    let mut helper = Helper::start();

    let error = helper
        .client
        .read_directory(&temp.path().join("none"), &mut |record| {
            panic!("{record:?}")
        })
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::NotFound, "{error:?}");
    helper
        .call(Request::CreateDirectory(temp.path().join("after")))
        .unwrap();
    assert!(temp.path().join("after").is_dir());
    helper.exit();
}

/// Given a frame of records with a name that would lead out of the folder, when the client reads it,
/// then it is malformed: nothing of it is handed on.
#[test]
fn a_record_whose_name_leads_out_of_the_folder_is_malformed() {
    for name in ["..", r"a\b", r"C:\x", "."] {
        let record = crate::platform::files::DirectoryRecord {
            name: name.into(),
            attributes: crate::platform::files::Attributes::default(),
            size: 0,
            allocated: None,
            created: None,
            accessed: None,
            modified: None,
            changed: None,
            link: None,
            owner: None,
            group: None,
        };
        let mut bytes = Vec::new();
        records::put_record(&mut bytes, &record).unwrap();
        let read = records::read_records(&bytes, &mut |record| panic!("{record:?}"));
        assert_eq!(read.unwrap_err().kind(), ErrorKind::InvalidData, "{name}");
    }
}
