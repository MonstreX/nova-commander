//! What a copy keeps besides the contents on Unix (ADR-0009 §9, far2l's "Access rights" and times;
//! review of the Linux implementation E10: `tests_keep` is Windows' ACLs): the mode by "Copy", the umask's
//! by "Inherit", the mode less set-user-ID by "Default" (far2l's `CopyAccessMode`), a folder's mode after
//! what went into it, the times when asked. Only the tests' own temporary files.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use super::tests::{Script, request};
use super::*;

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// The process's umask, as `/proc` tells it.
fn umask() -> u32 {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    (status.lines())
        .find_map(|line| line.strip_prefix("Umask:"))
        .and_then(|value| u32::from_str_radix(value.trim(), 8).ok())
        .unwrap_or(0o022)
}

fn copied_with(source: &Path, target: &Path, rights: Rights) -> std::path::PathBuf {
    let mut plan = request(&[source.to_path_buf()], target, false, Existing::Ask);
    plan.keep.rights = rights;
    let report = run(&plan, &mut Script::default());
    assert!(report.failures.is_empty(), "{report:?}");
    target.join(source.file_name().unwrap())
}

#[test]
fn copy_keeps_the_mode_inherit_takes_the_umask_s_and_default_drops_set_user_id() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("tool");
    fs::write(&source, "#!/bin/sh\n").unwrap();
    set_mode(&source, 0o4750);
    for (rights, folder) in [
        (Rights::Copy, "copy"),
        (Rights::Inherit, "inherit"),
        (Rights::Default, "default"),
    ] {
        let target = temp.path().join(folder);
        fs::create_dir(&target).unwrap();
        let made = copied_with(&source, &target, rights);
        let wanted = match rights {
            // The owner and group are the source's (the user's own): set-user-ID kept.
            Rights::Copy => 0o4750,
            Rights::Inherit => 0o666 & !umask(),
            // far2l's `CopyAccessMode`: the source's mode less set-user-ID, the umask aside.
            Rights::Default => 0o750,
        };
        assert_eq!(mode(&made), wanted, "{rights:?}");
    }
}

/// Review C7: a read-only folder copied with its mode gets it after what went into it.
#[test]
fn a_read_only_folder_copied_with_its_mode_gets_it_after_its_files() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("shut");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("in.txt"), "in").unwrap();
    set_mode(&source, 0o555);
    let target = temp.path().join("target");
    fs::create_dir(&target).unwrap();
    let made = copied_with(&source, &target, Rights::Copy);
    set_mode(&source, 0o755);
    assert_eq!(fs::read(made.join("in.txt")).unwrap(), b"in");
    assert_eq!(mode(&made), 0o555);
    set_mode(&made, 0o755);
}

#[test]
fn the_times_are_kept_when_asked() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("old.txt");
    fs::write(&source, "old").unwrap();
    let old = UNIX_EPOCH + Duration::from_secs(1_200_000_000);
    let accessed = UNIX_EPOCH + Duration::from_secs(1_300_000_000);
    let file = fs::File::options().write(true).open(&source).unwrap();
    file.set_times(
        fs::FileTimes::new()
            .set_modified(old)
            .set_accessed(accessed),
    )
    .unwrap();
    drop(file);
    let target = temp.path().join("target");
    fs::create_dir(&target).unwrap();
    let mut plan = request(&[source], &target, false, Existing::Ask);
    plan.keep.timestamps = true;
    let report = run(&plan, &mut Script::default());
    assert!(report.failures.is_empty(), "{report:?}");
    let copy = fs::metadata(target.join("old.txt")).unwrap();
    assert_eq!(copy.modified().unwrap(), old);
    assert_eq!(copy.accessed().unwrap(), accessed);
}
