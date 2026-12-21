//! Copy and move with an end in a plugin's panel (ADR-0016 §13, 5c-2): the engine against the probe's
//! provider - files in and out in several chunks, a move within its panel one rename, a move across its
//! panels a copy and a removal, an overwrite through a temporary name, a write it refuses mid-file.
//! Each test names its probe alone: the providers' list is the program's. On every system the probe is
//! built for (review of the Linux implementation E10: they ran on Windows only).

use std::fs;

use super::tests::Script;
use super::tests_vfs::{LONG, clean, copy_into, over};
use super::*;
use crate::plugin_host::PluginHost;
use crate::plugin_host::tests::{install_probe, load};
use crate::vfs::provider_for;
use crate::vfs::transfer_settings::{Resume, TextMode, TransferSettings};

/// The probe loaded as plugin `name`; its log's folder.
pub(super) fn probe(name: &str) -> (tempfile::TempDir, PluginHost) {
    let temp = tempfile::tempdir().unwrap();
    let manifest =
        format!(r#"{{"name": "{name}", "version": "1", "api": 23, "library": "probe"}}"#);
    install_probe(temp.path(), name, &manifest);
    let host = load(temp.path(), &|_| true);
    assert!(host.failures.is_empty(), "{:?}", host.failures);
    (temp, host)
}

pub(super) fn read(path: &VfsPath) -> Vec<u8> {
    let mut data = Vec::new();
    std::io::Read::read_to_end(
        &mut *provider_for(path).unwrap().open_read(path).unwrap(),
        &mut data,
    )
    .unwrap();
    data
}

fn exists(path: &VfsPath) -> bool {
    provider_for(path)
        .and_then(|provider| provider.stat(path))
        .is_ok()
}

pub(super) fn log(temp: &tempfile::TempDir, name: &str) -> String {
    fs::read_to_string(temp.path().join("Logs").join(format!("{name}.log"))).unwrap_or_default()
}

/// `LONG` bytes that are not all alike.
fn long() -> Vec<u8> {
    (0..LONG).map(|at| (at % 251) as u8).collect()
}

#[test]
fn files_go_in_and_out_of_a_plugins_panel_in_several_chunks() {
    let (_temp, _host) = probe("transferone");
    let disk = tempfile::tempdir().unwrap();
    fs::write(disk.path().join("big.bin"), long()).unwrap();
    let panel = VfsPath::in_session("transferone", "one", "/docs");
    let request = copy_into(&[&VfsPath::local(disk.path().join("big.bin"))], &panel);
    clean(&run(&request, &mut Script::default()));
    assert_eq!(read(&panel.join("big.bin")), long(), "in");
    let out = tempfile::tempdir().unwrap();
    let request = copy_into(&[&panel.join("big.bin")], &VfsPath::local(out.path()));
    clean(&run(&request, &mut Script::default()));
    assert_eq!(fs::read(out.path().join("big.bin")).unwrap(), long(), "out");
}

#[test]
fn a_move_within_a_panel_is_one_rename_and_across_panels_a_copy_and_a_removal() {
    let (temp, _host) = probe("transfertwo");
    let one = VfsPath::in_session("transfertwo", "one", "/");
    let request = over(
        &[&one.join("readme.txt")],
        &one.join("docs"),
        true,
        Existing::Ask,
    );
    clean(&run(&request, &mut Script::default()));
    assert!(log(&temp, "transfertwo").contains("renamed one:/readme.txt to /docs/readme.txt"));
    assert!(!log(&temp, "transfertwo").contains("made file"), "no copy");
    let two = VfsPath::in_session("transfertwo", "two", "/");
    let request = over(
        &[&one.join("docs").join("a.txt")],
        &two,
        true,
        Existing::Ask,
    );
    clean(&run(&request, &mut Script::default()));
    assert_eq!(read(&two.join("a.txt")), b"a");
    assert!(
        !exists(&one.join("docs").join("a.txt")),
        "the source removed"
    );
    let told = log(&temp, "transfertwo");
    assert!(told.contains("made file two:/a.txt") && told.contains("removed one:/docs/a.txt"));
}

#[test]
fn an_existing_file_in_a_plugins_panel_is_overwritten_whole() {
    let (_temp, _host) = probe("transferthree");
    let disk = tempfile::tempdir().unwrap();
    fs::write(disk.path().join("readme.txt"), "replaced").unwrap();
    let panel = VfsPath::in_session("transferthree", "one", "/");
    let source = VfsPath::local(disk.path().join("readme.txt"));
    let request = over(&[&source], &panel, false, Existing::Overwrite);
    clean(&run(&request, &mut Script::default()));
    assert_eq!(read(&panel.join("readme.txt")), b"replaced");
    let mut names = Vec::new();
    provider_for(&panel)
        .unwrap()
        .list(
            &panel,
            &std::sync::atomic::AtomicBool::new(false),
            &mut |entry| {
                names.push(entry.name);
            },
        )
        .unwrap();
    assert_eq!(
        names.iter().filter(|name| name.contains("readme")).count(),
        1,
        "{names:?}"
    );
}

#[test]
fn a_write_the_plugin_refuses_mid_file_leaves_no_part_and_keeps_a_moves_source() {
    let (_temp, _host) = probe("transferfour");
    let disk = tempfile::tempdir().unwrap();
    let source = disk.path().join("full.bin");
    fs::write(&source, long()).unwrap();
    let panel = VfsPath::in_session("transferfour", "one", "/");
    let request = over(&[&VfsPath::local(&source)], &panel, true, Existing::Ask);
    let mut host = Script::answering(&[Reply::once(Answer::Skip)]);
    let report = run(&request, &mut host);
    assert_eq!(report.failures.len(), 1, "{report:?}");
    assert!(!exists(&panel.join("full.bin")), "the part removed");
    assert_eq!(
        fs::read(&source).unwrap(),
        long(),
        "the move's source stays"
    );
}

#[test]
fn a_files_size_and_date_are_told_before_it_is_written() {
    let (temp, _host) = probe("transferfive");
    let disk = tempfile::tempdir().unwrap();
    let source = disk.path().join("dated.txt");
    fs::write(&source, "12345").unwrap();
    let date = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_200_000_000);
    let file = fs::File::options().write(true).open(&source).unwrap();
    file.set_modified(date).unwrap();
    drop(file);
    let one = VfsPath::in_session("transferfive", "one", "/");
    let two = VfsPath::in_session("transferfive", "two", "/");
    let source = VfsPath::local(source);
    clean(&run(&copy_into(&[&source], &one), &mut Script::default()));
    let told = log(&temp, "transferfive");
    let coming = told.find("coming one:/dated.txt of 5 at 1200000000\n");
    let made = told.find("made file one:/dated.txt");
    assert!(coming.is_some() && coming < made, "told first: {told}");
    // Within the panel: its source is read while it is written. To another panel it is not its own.
    let copied = one.join("docs");
    clean(&run(
        &copy_into(&[&one.join("dated.txt")], &copied),
        &mut Script::default(),
    ));
    clean(&run(
        &copy_into(&[&one.join("dated.txt")], &two),
        &mut Script::default(),
    ));
    let told = log(&temp, "transferfive");
    assert!(told.contains("coming one:/docs/dated.txt of 5 at 1200000000 from a panel\n"));
    assert!(
        told.contains("coming two:/dated.txt of 5 at 1200000000"),
        "{told}"
    );
    // Written over, the new file is told of under its temporary name.
    let request = over(&[&source], &one, false, Existing::Overwrite);
    clean(&run(&request, &mut Script::default()));
    let told = log(&temp, "transferfive");
    assert_eq!(told.matches(" of 5 at 1200000000").count(), 4, "{told}");
    // A disk's file of no length may be a system's file that has bytes all the same (Linux's `/proc`).
    let empty = disk.path().join("empty.txt");
    fs::write(&empty, "").unwrap();
    let empty = VfsPath::local(empty);
    clean(&run(&copy_into(&[&empty], &two), &mut Script::default()));
    let told = log(&temp, "transferfive");
    assert!(told.contains("coming two:/empty.txt of ? at"), "{told}");
}

/// A copy written as text is told of with no size where its lines' ends change it, and one that keeps no
/// time with no date.
#[test]
fn a_copy_written_as_text_or_with_no_time_kept_is_told_so() {
    let (temp, _host) = probe("transfersix");
    let disk = tempfile::tempdir().unwrap();
    let source = disk.path().join("lines.txt");
    fs::write(&source, "a\r\nb\r\n").unwrap();
    let panel = VfsPath::in_session("transfersix", "one", "/");
    let mut request = copy_into(&[&VfsPath::local(source)], &panel);
    request.transfer_settings = Some(Box::new(TransferSettings {
        text: TextMode::All,
        keep_time: false,
        ..TransferSettings::default()
    }));
    clean(&run(&request, &mut Script::default()));
    let told = log(&temp, "transfersix");
    let size = match crate::platform::LINE_BREAK.len() > 1 {
        true => "?",
        false => "6",
    };
    let line = format!("coming one:/lines.txt of {size} at none\n");
    assert!(told.contains(&line), "{told}");
}

/// A copy resumed through its `.filepart` tells of that file before it is begun.
#[test]
fn a_file_resumed_through_its_part_is_told_of_before_it_is_begun() {
    let (temp, _host) = probe("transferseven");
    let disk = tempfile::tempdir().unwrap();
    let source = disk.path().join("big.bin");
    fs::write(&source, long()).unwrap();
    let panel = VfsPath::in_session("transferseven", "one", "/");
    let mut request = copy_into(&[&VfsPath::local(source)], &panel);
    request.transfer_settings = Some(Box::new(TransferSettings {
        resume: Resume::On,
        ..TransferSettings::default()
    }));
    clean(&run(&request, &mut Script::default()));
    assert_eq!(read(&panel.join("big.bin")), long());
    let told = log(&temp, "transferseven");
    let coming = told.find(&format!("coming one:/big.bin.filepart of {LONG} at "));
    let made = told.find("made file one:/big.bin.filepart");
    assert!(coming.is_some() && coming < made, "told first: {told}");
}
