//! A copy with a server's side and its plugin's transfer settings, the server played by `tree://`: the
//! names, the text mode (Verify comparing what was written), the rights an upload gives, the times
//! kept or not, a download's read-only mark and an upload's source's archive mark.

use std::fs;

use super::super::tests::Script;
use super::super::tests_vfs::{clean, copy_into};
use super::super::{Answer, Reply, Report, Request, run};
use super::DISK_LINES_DIFFER;
use crate::platform::files::{Attributes, Flag};
use crate::vfs::test_tree as tree;
use crate::vfs::transfer_settings::{NameCase, TextMode as Text, TransferSettings};
use crate::vfs::{VfsPath, provider_for};

fn with_settings(mut request: Request, settings: TransferSettings) -> Request {
    request.transfer_settings = Some(Box::new(settings));
    request
}

fn copied(request: &Request) -> Report {
    run(request, &mut Script::default())
}

#[test]
fn an_upload_changes_the_names_writes_text_and_gives_the_rights() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("Read%3AMe.TXT");
    fs::write(&file, b"a\r\nb\r\n").unwrap();
    fs::create_dir(temp.path().join("Docs")).unwrap();
    fs::write(temp.path().join("Docs").join("X.BIN"), b"x\r\n").unwrap();
    let root = tree::root("server-up");
    let target = tree::dir(&root.join("t"));
    let settings = TransferSettings {
        name_case: NameCase::Lower,
        replace_invalid: true,
        text: Text::Masks("*.txt; *.ini".to_string()),
        rights: Some(0o640),
        add_x: true,
        ..TransferSettings::default()
    };
    let sources = [
        VfsPath::local(&file),
        VfsPath::local(temp.path().join("Docs")),
    ];
    let mut request = copy_into(&[&sources[0], &sources[1]], &target);
    request.keep.verify = true;
    clean(&copied(&with_settings(request, settings)));
    // A Linux disk's lines end as the server's: kept (the second review, far2l's).
    let text: &[u8] = if DISK_LINES_DIFFER {
        b"a\nb\n"
    } else {
        b"a\r\nb\r\n"
    };
    assert_eq!(tree::read(&target.join("read:me.txt")), text);
    let docs = target.join("docs");
    assert_eq!(tree::read(&docs.join("x.bin")), b"x\r\n", "binary");
    assert_eq!(
        tree::given("server-up"),
        [
            "tree://server-up/t/read:me.txt 640 modified=true",
            "tree://server-up/t/docs/x.bin 640 modified=true",
            "tree://server-up/t/docs 750 modified=false",
        ]
    );
}

#[test]
fn a_download_writes_windows_names_and_text_and_drops_read_only() {
    let root = tree::root("server-down");
    let source = tree::write(&root.join("a:b."), b"x\ny\n");
    tree::read_only(&source);
    let temp = tempfile::tempdir().unwrap();
    let target = VfsPath::local(temp.path());
    let settings = TransferSettings {
        text: Text::All,
        name_case: NameCase::Upper,
        ..TransferSettings::default()
    };
    let mut request = copy_into(&[&source], &target);
    request.keep.verify = true;
    clean(&copied(&with_settings(request, settings)));
    let written = temp.path().join("A%3AB%2E");
    let text: &[u8] = if DISK_LINES_DIFFER {
        b"x\r\ny\r\n"
    } else {
        b"x\ny\n"
    };
    assert_eq!(fs::read(&written).unwrap(), text);
    assert_eq!(DISK_LINES_DIFFER, cfg!(windows), "CR/LF on Windows only");
    assert!(!fs::metadata(&written).unwrap().permissions().readonly());
}

#[test]
fn a_kept_read_only_mark_comes_down() {
    let root = tree::root("server-down-ro");
    let source = tree::write(&root.join("ro.txt"), b"r");
    tree::read_only(&source);
    let temp = tempfile::tempdir().unwrap();
    let request = copy_into(&[&source], &VfsPath::local(temp.path()));
    let settings = TransferSettings {
        keep_read_only: true,
        ..TransferSettings::default()
    };
    clean(&copied(&with_settings(request, settings)));
    let written = temp.path().join("ro.txt");
    let read_only = fs::metadata(&written).unwrap().permissions().readonly();
    assert_eq!(
        read_only,
        cfg!(windows),
        "Windows' mark; Unix keeps no marks"
    );
    if read_only {
        let plain = Attributes::from_windows_bits(0).with(Flag::ReadOnly, false);
        crate::platform::files::set_attributes(&written, plain).unwrap();
    }
}

#[test]
fn without_preserve_timestamp_no_time_goes_up() {
    let temp = tempfile::tempdir().unwrap();
    let file = VfsPath::local(temp.path().join("a.txt"));
    fs::write(temp.path().join("a.txt"), b"a").unwrap();
    let root = tree::root("server-no-time");
    let request = copy_into(&[&file], &root);
    let settings = TransferSettings {
        keep_time: false,
        rights: Some(0o600),
        ..TransferSettings::default()
    };
    clean(&copied(&with_settings(request, settings)));
    assert_eq!(
        tree::given("server-no-time"),
        ["tree://server-no-time/a.txt 600 modified=false"]
    );
}

#[test]
fn a_refused_rights_change_is_told_unless_ignored() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("a.txt"), b"a").unwrap();
    let file = VfsPath::local(temp.path().join("a.txt"));
    let settings = TransferSettings {
        rights: Some(0o644),
        ..TransferSettings::default()
    };
    let denied = std::io::ErrorKind::PermissionDenied;
    let root = tree::root("server-perm");
    tree::fail_call("set-times", &root.join("a.txt"), denied, 1);
    let told = copied(&with_settings(copy_into(&[&file], &root), settings.clone()));
    assert_eq!(told.not_kept.len(), 1, "{:?}", told.not_kept);
    let other = tree::root("server-perm-ignored");
    tree::fail_call("set-times", &other.join("a.txt"), denied, 1);
    let ignoring = TransferSettings {
        ignore_rights_errors: true,
        ..settings
    };
    clean(&copied(&with_settings(
        copy_into(&[&file], &other),
        ignoring,
    )));
}

#[test]
fn an_uploads_source_loses_its_archive_mark_when_asked() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("a.txt"), b"a").unwrap();
    let file = VfsPath::local(temp.path().join("a.txt"));
    let archived = |path: &VfsPath| {
        let entry = provider_for(path).unwrap().stat(path).unwrap();
        entry.attributes.has(Flag::Archive)
    };
    let had = archived(&file);
    let root = tree::root("server-archive");
    let settings = TransferSettings {
        clear_archive: true,
        ..TransferSettings::default()
    };
    clean(&copied(&with_settings(
        copy_into(&[&file], &root),
        settings,
    )));
    assert!(!archived(&file), "cleared (had it: {had})");
    assert_eq!(had, cfg!(windows), "a new file on Windows is archived");
}

#[test]
fn a_disks_copy_takes_no_settings() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("A.TXT"), b"a\r\n").unwrap();
    let root = tree::root("server-none");
    let file = VfsPath::local(temp.path().join("A.TXT"));
    clean(&copied(&copy_into(&[&file], &root)));
    assert_eq!(tree::read(&root.join("A.TXT")), b"a\r\n");
    assert!(tree::given("server-none").is_empty());
}

/// U5 review: a server's file copied to a server (two panels of one session too) keeps its bytes, the
/// text mode only between a disk and a server.
#[test]
fn a_copy_between_servers_takes_no_text_mode() {
    let root = tree::root("server-both");
    let source = tree::write(&root.join("a.txt"), b"a\r\nb\r\n");
    let target = tree::dir(&root.join("t"));
    let settings = TransferSettings {
        text: Text::Masks("*.txt".to_string()),
        ..TransferSettings::default()
    };
    clean(&copied(&with_settings(
        copy_into(&[&source], &target),
        settings,
    )));
    assert_eq!(tree::read(&target.join("a.txt")), b"a\r\nb\r\n");
}

/// U5 hardening: a server's name copied to a server keeps its `%XX` (neither side is Windows'), its
/// case changed as the settings say.
#[test]
fn a_name_between_servers_changes_its_case_only() {
    let root = tree::root("server-names-both");
    let source = tree::write(&root.join("A%3AB.TXT"), b"x");
    let target = tree::dir(&root.join("t"));
    let settings = TransferSettings {
        name_case: NameCase::Lower,
        replace_invalid: true,
        ..TransferSettings::default()
    };
    let request = with_settings(copy_into(&[&source], &target), settings);
    clean(&copied(&request));
    assert_eq!(tree::read(&target.join("a%3ab.txt")), b"x");
}

/// U5 review: a dialog opened for a server, its target typed onto a disk - the copy is a disk's, the
/// server's settings left out (no name changed, no text mode, the read-only mark kept).
#[test]
fn a_disks_copy_leaves_a_servers_settings_out() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("A%3AB.TXT");
    fs::write(&file, b"a\nb\n").unwrap();
    // The read-only mark by the standard library: Linux has no `set_attributes` (its stub refused, the
    // Linux check before alpha.18); on Windows it is the same attribute.
    let mut permissions = fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions).unwrap();
    let into = temp.path().join("into");
    fs::create_dir(&into).unwrap();
    let settings = TransferSettings {
        name_case: NameCase::Lower,
        replace_invalid: true,
        text: Text::Masks("*.txt".to_string()),
        ..TransferSettings::default()
    };
    let request = copy_into(&[&VfsPath::local(&file)], &VfsPath::local(&into));
    clean(&copied(&with_settings(request, settings)));
    let copy = into.join("A%3AB.TXT");
    assert_eq!(fs::read(&copy).unwrap(), b"a\nb\n", "as it was");
    let read_only = fs::metadata(&copy).unwrap().permissions().readonly();
    assert!(
        read_only || !cfg!(windows),
        "a disk's copy keeps Windows' mark"
    );
    // Windows keeps a read-only file from the temporary folder's removal; Linux does not.
    if cfg!(windows) {
        let plain = Attributes::from_windows_bits(0).with(Flag::ReadOnly, false);
        for made in [&copy, &file] {
            crate::platform::files::set_attributes(made, plain).unwrap();
        }
    }
}

#[test]
fn a_servers_files_are_copied_as_their_folders_listing_gave_them() {
    let folder = tree::dir(&tree::root("server-listed").join("many"));
    tree::write(&folder.join("a"), b"one");
    tree::write(&folder.join("b"), b"two");
    let inner = tree::dir(&folder.join("in"));
    tree::write(&inner.join("c"), b"three");
    let temp = tempfile::tempdir().unwrap();
    let report = copied(&copy_into(&[&folder], &VfsPath::local(temp.path())));
    assert!(report.failures.is_empty(), "{report:?}");
    let many = temp.path().join("many");
    assert_eq!(fs::read(many.join("a")).unwrap(), b"one");
    assert_eq!(fs::read(many.join("in").join("c")).unwrap(), b"three");
    let stats = tree::stats("server-listed");
    for file in ["many/a", "many/b", "many/in/c"] {
        let path = format!("tree://server-listed/{file}");
        assert!(!stats.contains(&path), "{file} asked again: {stats:#?}");
    }
    let inner = "tree://server-listed/many/in".to_string();
    assert!(stats.contains(&inner), "a folder is asked about");
}

#[test]
fn files_go_into_a_servers_folder_made_here_without_a_look_first() {
    let temp = tempfile::tempdir().unwrap();
    let up = temp.path().join("up");
    fs::create_dir(&up).unwrap();
    fs::write(up.join("a"), b"one").unwrap();
    fs::write(up.join("b"), b"two").unwrap();
    let root = tree::root("server-fresh");
    let folder = VfsPath::local(&up);
    clean(&copied(&copy_into(&[&folder], &root)));
    assert_eq!(tree::read(&root.join("up").join("b")), b"two");
    let stats = tree::stats("server-fresh");
    let asked = |name: &str| stats.contains(&format!("tree://server-fresh/up/{name}"));
    assert!(!asked("a") && !asked("b"), "made here: {stats:#?}");
    // Into the folder there now: each file looked at, as before (and found: skipped).
    let mut host = Script {
        replies: std::collections::VecDeque::from([
            Reply::once(Answer::Skip),
            Reply::once(Answer::Skip),
        ]),
        ..Script::default()
    };
    clean(&run(&copy_into(&[&folder], &root), &mut host));
    assert_eq!(host.asked.len(), 2, "both found there: {:?}", host.asked);
    let stats = tree::stats("server-fresh");
    assert!(stats.contains(&"tree://server-fresh/up/a".to_string()));
}

#[test]
fn a_name_taken_twice_in_a_folder_made_here_is_looked_at_the_second_time() {
    // A server's folder of names differing only in case, copied to another server in lower case.
    let folder = tree::dir(&tree::root("server-twice-from").join("up"));
    tree::write(&folder.join("A.TXT"), b"upper");
    tree::write(&folder.join("a.txt"), b"lower");
    let settings = TransferSettings {
        name_case: NameCase::Lower,
        ..TransferSettings::default()
    };
    let root = tree::root("server-twice");
    let request = with_settings(copy_into(&[&folder], &root), settings);
    let mut host = Script {
        replies: std::collections::VecDeque::from([Reply::once(Answer::Skip)]),
        ..Script::default()
    };
    clean(&run(&request, &mut host));
    assert_eq!(tree::read(&root.join("up").join("a.txt")), b"upper");
    assert_eq!(
        host.asked.len(),
        1,
        "the second looked at, found, asked about: {:?}",
        host.asked
    );
}

/// U5 review: a disk's name the settings read back into one that leaves its folder (`.%2E` as `..`,
/// `..%5Cx` as `..\x` on a Windows server) fails; nothing is written beside the target.
#[test]
fn an_uploads_name_read_back_never_leaves_its_folder() {
    let temp = tempfile::tempdir().unwrap();
    let up = temp.path().join(".%2E");
    fs::create_dir(&up).unwrap();
    fs::write(up.join("x"), b"x").unwrap();
    let file = temp.path().join("..%5Cy");
    fs::write(&file, b"y").unwrap();
    let root = tree::root("server-escape");
    let target = tree::dir(&root.join("t"));
    let settings = TransferSettings {
        replace_invalid: true,
        ..TransferSettings::default()
    };
    let sources = [&VfsPath::local(&up), &VfsPath::local(&file)];
    let report = copied(&with_settings(copy_into(&sources, &target), settings));
    assert_eq!(report.failures.len(), 2, "{report:?}");
    assert!(report.failures[0].contains(".."), "{report:?}");
    let stop = std::sync::atomic::AtomicBool::new(false);
    let names = |folder: &VfsPath| super::super::sides::names(folder, &stop).unwrap();
    assert_eq!(names(&root), ["t"], "nothing beside the target");
    assert!(names(&target).is_empty(), "nothing in it");
}

#[test]
fn a_copy_into_a_servers_root_goes_into_it_unasked() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("keep.txt");
    fs::write(&file, b"kept").unwrap();
    let root = tree::root("server-root");
    // An FTP or SCP server refusing to say what "/" is (U5e's stands: the copy wrote a file "/").
    tree::fail_call("stat", &root, std::io::ErrorKind::PermissionDenied, 9);
    let report = copied(&copy_into(&[&VfsPath::local(&file)], &root));
    clean(&report);
    assert_eq!(tree::read(&root.join("keep.txt")), b"kept");
    let named = VfsPath::parse("tree://server-root/t");
    tree::fail_call("stat", &named, std::io::ErrorKind::NotFound, 1);
    assert!(
        !super::super::sides::leads_to_folder(&named).unwrap_or(false),
        "a named target is still asked about"
    );
}

/// A server's name that holds a `\` of its own is a name, not a path, on another server: it is not
/// one the settings made gain a separator.
#[test]
fn a_servers_backslash_in_a_name_goes_to_a_server() {
    let root = tree::root("server-backslash");
    let from = tree::dir(&root.join("from"));
    let source = tree::write(&from.join("a\\b"), b"slash");
    let into = tree::dir(&root.join("to"));
    let request = with_settings(copy_into(&[&source], &into), TransferSettings::default());
    clean(&copied(&request));
    assert_eq!(tree::read(&into.join("a\\b")), b"slash");
}

/// Without "Add X to directories" a folder gets the files' rights as they are.
#[test]
fn a_folder_gets_x_only_when_asked() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir(temp.path().join("d")).unwrap();
    fs::write(temp.path().join("d").join("f"), b"f").unwrap();
    let root = tree::root("server-no-x");
    let settings = TransferSettings {
        rights: Some(0o640),
        ..TransferSettings::default()
    };
    let folder = VfsPath::local(temp.path().join("d"));
    clean(&copied(&with_settings(
        copy_into(&[&folder], &root),
        settings,
    )));
    assert_eq!(
        tree::given("server-no-x"),
        [
            "tree://server-no-x/d/f 640 modified=true",
            "tree://server-no-x/d 640 modified=false",
        ]
    );
}

/// "Ignore permission errors" lets be a failure only where rights were given: the times alone, refused,
/// are told as ever.
#[test]
fn ignoring_permission_errors_needs_rights_given() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("a.txt"), b"a").unwrap();
    let file = VfsPath::local(temp.path().join("a.txt"));
    let root = tree::root("server-ignore-no-rights");
    let mut request = copy_into(&[&file], &root);
    request.keep.timestamps = true;
    let settings = TransferSettings {
        ignore_rights_errors: true,
        ..TransferSettings::default()
    };
    let report = copied(&with_settings(request, settings));
    assert_eq!(report.not_kept.len(), 1, "{:?}", report.not_kept);
    assert!(report.failures.is_empty(), "{report:?}");
}

/// The second review: "Ignore permission errors" with "Preserve timestamp" and no rights lets a refused
/// time be (WinSCP's: the rights or the times set); unticked, the refusal is told.
#[test]
fn ignoring_permission_errors_covers_the_times_kept() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("a.txt"), b"a").unwrap();
    let file = VfsPath::local(temp.path().join("a.txt"));
    let denied = std::io::ErrorKind::PermissionDenied;
    let settings = TransferSettings {
        keep_time: true,
        ..TransferSettings::default()
    };
    let root = tree::root("server-time-told");
    tree::fail_call("set-times", &root.join("a.txt"), denied, 1);
    let mut request = copy_into(&[&file], &root);
    request.keep.timestamps = true;
    let told = copied(&with_settings(request, settings.clone()));
    assert_eq!(told.not_kept.len(), 1, "{:?}", told.not_kept);
    let other = tree::root("server-time-ignored");
    tree::fail_call("set-times", &other.join("a.txt"), denied, 1);
    let ignoring = TransferSettings {
        ignore_rights_errors: true,
        ..settings
    };
    let mut request = copy_into(&[&file], &other);
    request.keep.timestamps = true;
    clean(&copied(&with_settings(request, ignoring)));
}

/// Without "Clear 'Archive' attribute" an upload's source keeps its mark.
#[test]
fn an_uploads_source_keeps_its_archive_mark_unless_asked() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("a.txt"), b"a").unwrap();
    let file = VfsPath::local(temp.path().join("a.txt"));
    let archived = |path: &VfsPath| {
        let entry = provider_for(path).unwrap().stat(path).unwrap();
        entry.attributes.has(Flag::Archive)
    };
    let had = archived(&file);
    let root = tree::root("server-archive-kept");
    let request = with_settings(copy_into(&[&file], &root), TransferSettings::default());
    clean(&copied(&request));
    assert_eq!(archived(&file), had);
    assert_eq!(had, cfg!(windows), "a new file on Windows is archived");
}

/// Into a server's folder made here, two names one but for their case (the server may not tell them
/// apart): the first written unasked, the second looked at first.
#[test]
fn a_name_one_but_for_case_is_looked_at_in_a_folder_made_here() {
    let folder = tree::dir(&tree::root("server-case-from").join("up"));
    tree::write(&folder.join("A"), b"upper");
    tree::write(&folder.join("a"), b"lower");
    let root = tree::root("server-case");
    clean(&copied(&copy_into(&[&folder], &root)));
    assert_eq!(tree::read(&root.join("up").join("A")), b"upper");
    assert_eq!(tree::read(&root.join("up").join("a")), b"lower");
    let stats = tree::stats("server-case");
    let asked = |name: &str| stats.contains(&format!("tree://server-case/up/{name}"));
    assert!(!asked("A"), "the first unasked: {stats:#?}");
    assert!(asked("a"), "the second looked at: {stats:#?}");
}

#[test]
fn a_disks_files_are_asked_about_as_before() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir(temp.path().join("up")).unwrap();
    fs::write(temp.path().join("up").join("a"), b"one").unwrap();
    let folder = VfsPath::local(temp.path().join("up"));
    let listed = crate::vfs::Entry {
        name: "a".to_string(),
        ..crate::vfs::Entry::default()
    };
    assert!(!super::super::sides::listed_file(&folder, &listed));
    let server = tree::root("server-disk");
    assert!(super::super::sides::listed_file(&server, &listed));
    let folder_entry = crate::vfs::Entry {
        is_dir: true,
        ..listed.clone()
    };
    assert!(!super::super::sides::listed_file(&server, &folder_entry));
    let link = crate::vfs::Entry {
        link: Some(crate::platform::files::LinkKind::Symlink),
        ..listed
    };
    assert!(!super::super::sides::listed_file(&server, &link));
}
