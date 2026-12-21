//! A copy into a plugin's panel on every system the probe is built for (review of the Linux
//! implementation E10: these ran on Windows only): a plugin that renames nothing overwritten in place, a
//! copy within such a panel through a whole copy; on Unix the times kept (Windows' marks too are
//! `tests_plugin_keep`).

use std::fs;

use super::tests::Script;
use super::tests_plugin::{log, probe, read};
use super::tests_vfs::{clean, copy_into, over};
use super::*;
use crate::vfs::provider_for;

/// A file and a folder put into a plugin's panel keep their last write time (Unix: no marks there).
#[cfg(unix)]
#[test]
fn a_file_and_a_folder_put_into_a_plugins_panel_keep_their_times() {
    use crate::platform::files::{self, FileTimes};
    use std::time::{Duration, UNIX_EPOCH};
    let (_temp, _host) = probe("keepunix");
    let disk = tempfile::tempdir().unwrap();
    let (file, folder) = (disk.path().join("old.txt"), disk.path().join("dated"));
    fs::write(&file, "old").unwrap();
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("in.txt"), "in").unwrap();
    let old = UNIX_EPOCH + Duration::from_secs(1_200_000_000);
    let times = FileTimes {
        modified: Some(old),
        ..FileTimes::default()
    };
    for path in [&file, &folder] {
        files::apply_kept(path, None, Some(&times)).times.unwrap();
    }
    let panel = VfsPath::in_session("keepunix", "one", "/");
    let (file, folder) = (VfsPath::local(file), VfsPath::local(folder));
    let mut request = copy_into(&[&file, &folder], &panel);
    request.keep.timestamps = true;
    clean(&run(&request, &mut Script::default()));
    for name in ["old.txt", "dated"] {
        let entry = provider_for(&panel)
            .unwrap()
            .stat(&panel.join(name))
            .unwrap();
        assert_eq!(entry.modified, Some(old), "{name}");
    }
}

#[test]
fn a_plugin_that_renames_nothing_is_overwritten_in_place_after_its_first_refusal() {
    let (temp, _host) = probe("keepfour");
    let disk = tempfile::tempdir().unwrap();
    fs::write(disk.path().join("readme.txt"), "one").unwrap();
    fs::write(disk.path().join(".hidden"), "two").unwrap();
    let sources = [
        VfsPath::local(disk.path().join("readme.txt")),
        VfsPath::local(disk.path().join(".hidden")),
    ];
    let panel = VfsPath::in_session("keepfour", "norename", "/");
    let request = over(
        &[&sources[0], &sources[1]],
        &panel,
        false,
        Existing::Overwrite,
    );
    clean(&run(&request, &mut Script::default()));
    assert_eq!(read(&panel.join("readme.txt")), b"one");
    assert_eq!(read(&panel.join(".hidden")), b"two");
    let mut names = Vec::new();
    let stop = std::sync::atomic::AtomicBool::new(false);
    (provider_for(&panel).unwrap())
        .list(&panel, &stop, &mut |entry| names.push(entry.name))
        .unwrap();
    assert_eq!(names.len(), 4, "no temporary copy left: {names:?}");
    let told = log(&temp, "keepfour");
    // The first under a temporary name, refused, then each in place.
    assert_eq!(told.matches("made file").count(), 3, "{told}");
    assert_eq!(told.matches("removed norename:").count(), 3, "{told}");
}

#[test]
fn within_a_panel_that_renames_nothing_each_file_replaces_its_target_through_a_whole_copy() {
    let (temp, _host) = probe("keepfive");
    let panel = VfsPath::in_session("keepfive", "norename", "/");
    let docs = panel.join("docs");
    let sources = [panel.join("readme.txt"), panel.join(".hidden")];
    let both = [&sources[0], &sources[1]];
    clean(&run(&copy_into(&both, &docs), &mut Script::default()));
    let before = log(&temp, "keepfive").matches("made file").count();
    clean(&run(
        &over(&both, &docs, false, Existing::Overwrite),
        &mut Script::default(),
    ));
    assert_eq!(read(&docs.join("readme.txt")), b"Hello probe!");
    let told = log(&temp, "keepfive");
    // A source in the same panel might be its target under another name: never removed before a
    // whole copy of it is there (each under a temporary name, then written in its place).
    assert_eq!(told.matches("made file").count() - before, 4, "{told}");
    // What is told before it (API 23) and its end (API 9) are no making nor removing: counted on their
    // own.
    let temporary = |what: &str| {
        (told.lines())
            .filter(|line| line.contains(what) && line.contains(".nc-tmp"))
            .count()
    };
    let (coming, ended) = (temporary("coming "), temporary("ended file"));
    assert_eq!(
        told.matches(".nc-tmp").count() - coming - ended,
        4,
        "made and removed twice: {told}"
    );
    assert_eq!(coming, 2, "each temporary file told of before: {told}");
    assert_eq!(ended, 2, "each temporary file's end told: {told}");
    assert!(
        read(&panel.join("readme.txt")) == b"Hello probe!",
        "the sources stay"
    );
}
