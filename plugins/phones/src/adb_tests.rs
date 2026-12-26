#[path = "adb/played.rs"]
mod played;

use std::time::{Duration, UNIX_EPOCH};

use tempfile::TempDir;

use super::*;
use played::Played;

const NEW: &str = "shell_v2,cmd,stat_v2,ls_v2,fixed_push_mkdir";
const OLD: &str = "cmd";

/// A phone with a photo in `/sdcard/DCIM`, a card and a system's folder.
fn phone(features: &str) -> (TempDir, Played, Adb) {
    let root = tempfile::tempdir().unwrap();
    for folder in ["sdcard/DCIM", "storage/1A2B-3C4D", "system/bin"] {
        std::fs::create_dir_all(root.path().join(folder)).unwrap();
    }
    std::fs::write(root.path().join("sdcard/DCIM/a.jpg"), b"Hello phone!").unwrap();
    std::fs::write(root.path().join("system/bin/sh"), b"shell").unwrap();
    let played = Played::new(root.path(), features);
    let found = super::found(Server::at(played.port));
    let names: Vec<&str> = found.iter().map(|found| found.name.as_str()).collect();
    assert_eq!(names, ["Pixel 6 (ADB)"]);
    let known = Server::at(played.port).phones().unwrap().remove(0);
    let adb = Adb::open(Server::at(played.port), &known).unwrap();
    (root, played, adb)
}

fn stop() -> Stop {
    Stop::default()
}

fn names(items: &[Item]) -> Vec<&str> {
    let mut names: Vec<&str> = items.iter().map(|item| item.name.as_str()).collect();
    names.sort_unstable();
    names
}

fn listed(adb: &mut Adb, path: &str) -> Vec<String> {
    let items = adb.list(path, &stop()).unwrap();
    names(&items).into_iter().map(str::to_string).collect()
}

fn put(adb: &mut Adb, path: &str, data: &[u8]) -> Result<(), Fault> {
    adb.make(path, data.len() as u64, None, &stop())?;
    adb.append(path, data.to_vec())?;
    adb.finish(path)
}

fn asked(played: &Played) -> Vec<String> {
    played.with(|phone| std::mem::take(&mut phone.asked))
}

#[test]
fn its_storages_and_folders_are_listed_in_either_form() {
    for features in [NEW, OLD] {
        let (_root, played, mut adb) = phone(features);
        storages_and_facts(&mut adb);
        entries_and_refusals(&played, &mut adb);
    }
}

/// The storages at the top with their room, the phone's facts, the folders of each storage.
fn storages_and_facts(adb: &mut Adb) {
    let top = adb.list("/", &stop()).unwrap();
    let shown: Vec<(&str, &str)> = (top.iter())
        .map(|item| (item.name.as_str(), item.note.as_str()))
        .collect();
    let expected = [
        ("Internal storage", "1.0 MB free of 2.0 MB"),
        ("Card 1A2B-3C4D", ""),
        ("File system", ""),
    ];
    assert_eq!(shown, expected);
    let facts = adb.facts();
    assert_eq!(
        (facts.maker.as_str(), facts.model.as_str()),
        ("Google", "Pixel 6")
    );
    assert_eq!(
        (facts.version.as_str(), facts.serial.as_str()),
        ("15", "R58M")
    );
    assert_eq!(listed(adb, "/Internal storage"), ["DCIM"]);
    assert_eq!(listed(adb, "/Card 1A2B-3C4D"), [""; 0]);
    let top = listed(adb, "/File system");
    assert_eq!(top, ["sdcard", "storage", "system"]);
}

/// A file's and a folder's facts, a name not there, a folder shut, a stop and what follows it.
fn entries_and_refusals(played: &Played, adb: &mut Adb) {
    let photo = adb.stat("/Internal storage/DCIM/a.jpg", &stop()).unwrap();
    assert!(
        !photo.folder && photo.size == 12 && photo.modified.is_some(),
        "{photo:?}"
    );
    assert!(adb.stat("/Internal storage", &stop()).unwrap().folder);
    let none = adb.stat("/Internal storage/none", &stop());
    assert_eq!(none, Err(Fault::NotFound));
    let none = adb.list("/Internal storage/none", &stop());
    assert_eq!(none, Err(Fault::NotFound), "told from an empty one");
    assert_eq!(adb.list("/Card 9/x", &stop()), Err(Fault::NotFound));
    played.with(|phone| phone.shut.push("/system".to_string()));
    assert_eq!(adb.list("/File system/system", &stop()), Err(Fault::Denied));
    let stopped = stop();
    stopped.set();
    assert_eq!(adb.list("/File system", &stopped), Err(Fault::Cancelled));
    assert_eq!(listed(adb, "/Internal storage"), ["DCIM"], "after a stop");
}

#[test]
fn a_link_shows_what_it_leads_to_and_is_deleted_itself() {
    for features in [NEW, OLD] {
        let (root, played, mut adb) = phone(features);
        played.with(|phone| {
            for (link, target) in [("d", "/sdcard"), ("f", "/system/bin/sh"), ("b", "/none")] {
                phone.links.insert(format!("/{link}"), target.to_string());
            }
        });
        let items = adb.list("/File system", &stop()).unwrap();
        let of = |name: &str| items.iter().find(|item| item.name == name).unwrap();
        assert!(of("d").folder && of("d").link);
        assert!(!of("f").folder && of("f").link && !of("b").folder);
        if features == NEW {
            assert_eq!(of("f").size, 5, "the file's");
        }
        assert!(!of("system").link && of("system").folder);
        let shown = of("d").entry();
        assert_eq!(shown.attributes & 0x410, 0x410, "a link to a folder");
        assert_eq!(of("system").entry().attributes, 0);
        assert_eq!(listed(&mut adb, "/File system/d"), ["DCIM"]);
        asked(&played);
        adb.remove("/File system/d", true, &stop()).unwrap();
        assert_eq!(asked(&played), ["rm -f '/d'"]);
        assert!(root.path().join("sdcard/DCIM/a.jpg").exists());
    }
}

#[test]
fn what_may_not_be_described_is_shown_as_that() {
    let (_root, played, mut adb) = phone(NEW);
    played.with(|phone| phone.hidden.push("/system/bin/sh".to_string()));
    let items = adb.list("/File system/system/bin", &stop()).unwrap();
    assert_eq!(names(&items), ["sh"]);
    assert_eq!(items[0].modified, None);
    assert!(items[0].note.contains("nothing"), "{items:?}");
}

#[test]
fn a_file_is_read_on_from_where_it_was_left() {
    let (root, played, mut adb) = phone(NEW);
    let data: Vec<u8> = (0..300_000u32).flat_map(u32::to_le_bytes).collect();
    std::fs::write(root.path().join("sdcard/it's.bin"), &data).unwrap();
    let path = "/Internal storage/it's.bin";
    let mut read = |offset: usize, length| adb.read(path, offset as u64, length, &stop()).unwrap();
    let mut whole = read(0, 500_000);
    whole.extend(read(500_000, 500_000));
    whole.extend(read(1_000_000, 500_000));
    assert!(whole == data);
    assert_eq!(asked(&played), ["recv /sdcard/it's.bin"], "one request");
    assert!(read(700_001, 9) == data[700_001..700_010]);
    assert!(read(700_010, 9) == data[700_010..700_019]);
    assert!(read(data.len(), 9).is_empty());
    let expected = [
        "tail 700002 /sdcard/it's.bin",
        "tail 1200001 /sdcard/it's.bin",
    ];
    assert_eq!(asked(&played), expected);
    let none = adb.read("/Internal storage/none", 0, 9, &stop());
    assert_eq!(none, Err(Fault::NotFound));
    assert_eq!(
        adb.read("/Internal storage", 0, 9, &stop()),
        Err(Fault::Unsupported)
    );
}

/// The cable pulled out is never taken for a file's end.
#[test]
fn a_file_cut_short_is_no_whole_one() {
    let (root, played, mut adb) = phone(NEW);
    std::fs::write(root.path().join("sdcard/big"), vec![1; 100_000]).unwrap();
    played.with(|phone| phone.pulled = Some(10));
    for offset in [0, 5] {
        let cut = adb.read("/Internal storage/big", offset, 50_000, &stop());
        assert_eq!(cut, Err(Fault::Gone), "{offset}");
    }
}

#[test]
fn a_file_is_sent_with_its_date() {
    let (root, _played, mut adb) = phone(NEW);
    let data: Vec<u8> = (0..60_000u32).flat_map(u32::to_le_bytes).collect();
    let day = UNIX_EPOCH + Duration::from_secs(1_719_835_200);
    let path = "/Internal storage/DCIM/new, one.bin";
    adb.make(path, data.len() as u64, Some(day), &stop())
        .unwrap();
    // Others are read and written meanwhile.
    put(&mut adb, "/Card 1A2B-3C4D/b", b"").unwrap();
    assert_eq!(listed(&mut adb, "/Card 1A2B-3C4D"), ["b"]);
    for piece in data.chunks(100_000) {
        adb.append(path, piece.to_vec()).unwrap();
    }
    adb.finish(path).unwrap();
    let file = root.path().join("sdcard/DCIM/new, one.bin");
    assert!(std::fs::read(&file).unwrap() == data);
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), day);
    assert_eq!(put(&mut adb, path, b"x"), Err(Fault::Exists));
    assert!(std::fs::read(&file).unwrap() == data);
}

#[test]
fn a_file_that_cannot_be_whole_is_not_left() {
    let (root, played, mut adb) = phone(NEW);
    let path = "/Internal storage/new";
    let file = root.path().join("sdcard/new");
    adb.make(path, 4, None, &stop()).unwrap();
    adb.append(path, b"ab".to_vec()).unwrap();
    assert_eq!(adb.finish(path), Err(Fault::Changed));
    adb.make(path, 4, None, &stop()).unwrap();
    assert_eq!(adb.append(path, b"abcde".to_vec()), Err(Fault::Changed));
    assert_eq!(adb.append(path, b"a".to_vec()), Err(Fault::Gone));
    adb.make(path, 4, None, &stop()).unwrap();
    adb.abort(path);
    played.with(|phone| phone.shut.push("/sdcard/new".to_string()));
    assert_eq!(put(&mut adb, path, b"full"), Err(Fault::Full));
    assert!(!file.exists());
    played.with(|phone| phone.shut.push("/system".to_string()));
    assert_eq!(
        put(&mut adb, "/File system/system/x", b"x"),
        Err(Fault::Denied)
    );
    let nowhere = put(&mut adb, "/Internal storage/none/x", b"x");
    assert_eq!(nowhere, Err(Fault::NotFound));
}

#[test]
fn folders_and_names_are_changed_by_the_phones_shell() {
    let (root, _played, mut adb) = phone(NEW);
    let sdcard = root.path().join("sdcard");
    let (stop, at) = (stop(), |name: &str| format!("/Internal storage/{name}"));
    adb.make_folder(&at("it's"), &stop).unwrap();
    assert!(sdcard.join("it's").is_dir());
    assert_eq!(adb.make_folder(&at("it's"), &stop), Err(Fault::Exists));
    assert_eq!(adb.remove(&at("DCIM"), true, &stop), Err(Fault::NotEmpty));
    adb.remove(&at("it's"), true, &stop).unwrap();
    assert_eq!(adb.remove(&at("it's"), true, &stop), Err(Fault::NotFound));
    adb.rename(&at("DCIM/a.jpg"), &at("b.jpg"), false, &stop)
        .unwrap();
    put(&mut adb, &at("c.jpg"), b"new").unwrap();
    let rename = |adb: &mut Adb, from: &str, to: &str, replace| {
        adb.rename(&at(from), &at(to), replace, &stop)
    };
    assert_eq!(
        rename(&mut adb, "c.jpg", "b.jpg", false),
        Err(Fault::Exists)
    );
    assert_eq!(rename(&mut adb, "c.jpg", "DCIM", true), Err(Fault::Exists));
    rename(&mut adb, "c.jpg", "b.jpg", true).unwrap();
    assert_eq!(std::fs::read(sdcard.join("b.jpg")).unwrap(), b"new");
    rename(&mut adb, "b.jpg", "B.jpg", false).unwrap();
    assert_eq!(listed(&mut adb, "/Internal storage"), ["B.jpg", "DCIM"]);
    adb.remove(&at("B.jpg"), false, &stop).unwrap();
    let other = adb.rename(&at("DCIM"), "/Card 1A2B-3C4D/DCIM", false, &stop);
    assert_eq!(other, Err(Fault::Unsupported));
    assert_eq!(
        adb.remove("/Internal storage", true, &stop),
        Err(Fault::Unsupported)
    );
}

#[test]
fn a_phone_that_does_not_trust_the_computer_says_what_to_do() {
    let (_root, played, _adb) = phone(NEW);
    let server = Server::at(played.port);
    let open = |state: &str| {
        played.with(|phone| phone.listed = format!("R58M {state}\n"));
        let found = super::found(server).remove(0);
        assert_eq!(found.name, "R58M (ADB)");
        ((found.open)().err(), found.note)
    };
    let (fault, note) = open("unauthorized usb:1-2 transport_id:4");
    assert_eq!(fault, Some(Fault::Untrusted));
    assert!(note.contains("allow"), "{note}");
    let rights = open("no permissions (missing udev rules?); see [http://developer.android.com]");
    assert_eq!(rights.0, Some(Fault::NoRights));
    let offline = open("offline transport_id:4");
    assert_eq!(offline.0, Some(Fault::Other("offline".to_string())));
    assert_eq!(offline.1, "ADB: offline");
    played.with(|phone| phone.listed = "R58M device".to_string());
    let found = super::found(server).remove(0);
    played.with(|phone| phone.listed = String::new());
    assert_eq!((found.open)().err(), Some(Fault::Gone));
}

#[test]
fn without_a_server_there_are_no_phones() {
    // A port just let go: nobody answers there.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let free = port.local_addr().unwrap().port();
    drop(port);
    assert!(super::found(Server::at(free)).is_empty());
}

/// One file shown by two ways (`/sdcard` and the file system) is never moved onto itself: replaced by
/// its copy, then deleted as the source, it would be lost.
#[test]
fn a_file_is_never_moved_onto_itself_by_another_path() {
    let (root, played, mut adb) = phone(NEW);
    played.with(|phone| {
        phone
            .links
            .insert("/storage/emulated".to_string(), "/sdcard".to_string())
    });
    let (one, other) = (
        "/File system/storage/emulated/DCIM/a.jpg",
        "/Internal storage/DCIM/a.jpg",
    );
    assert_eq!(adb.rename(one, other, true, &stop()), Err(Fault::Itself));
    assert_eq!(adb.rename(other, one, true, &stop()), Err(Fault::Itself));
    assert_eq!(
        std::fs::read(root.path().join("sdcard/DCIM/a.jpg")).unwrap(),
        b"Hello phone!"
    );
}

/// Between the file system's mounts `mv` would copy a whole tree in one silent command: the program
/// copies it instead.
#[test]
fn a_move_to_another_mount_is_left_to_the_program() {
    let (root, played, mut adb) = phone(NEW);
    played.with(|phone| phone.mounts = vec!["/storage/1A2B-3C4D".to_string()]);
    let (from, card) = (
        "/File system/sdcard/DCIM",
        "/File system/storage/1A2B-3C4D/DCIM",
    );
    assert_eq!(
        adb.rename(from, card, false, &stop()),
        Err(Fault::Unsupported)
    );
    adb.rename(from, "/File system/system/DCIM", false, &stop())
        .unwrap();
    assert!(root.path().join("system/DCIM/a.jpg").exists());
}

/// A file read from its beginning again is read anew: it may have been replaced since.
#[test]
fn a_file_read_anew_is_never_gone_on_with_from_before() {
    let (root, played, mut adb) = phone(NEW);
    let file = root.path().join("sdcard/b.bin");
    std::fs::write(&file, vec![1; 200_000]).unwrap();
    let path = "/Internal storage/b.bin";
    assert_eq!(
        adb.read(path, 0, 100_000, &stop()).unwrap(),
        vec![1; 100_000]
    );
    std::fs::write(&file, vec![2; 200_000]).unwrap();
    assert_eq!(
        adb.read(path, 0, 100_000, &stop()).unwrap(),
        vec![2; 100_000]
    );
    assert_eq!(
        adb.read(path, 100_000, 100_000, &stop()).unwrap(),
        vec![2; 100_000]
    );
    let read = asked(&played)
        .into_iter()
        .filter(|asked| asked.starts_with("recv"));
    assert_eq!(read.count(), 2);
}

/// What is read on of a file comes from the file at that path now: once the program has moved it away,
/// put another in its place, deleted it or moved its folder, the stream it was read from before is not
/// gone on with.
#[test]
fn a_file_changed_by_the_program_is_never_read_on_from_before() {
    let (root, _played, mut adb) = phone(NEW);
    let sdcard = root.path().join("sdcard");
    let at = |name: &str| format!("/Internal storage/{name}");
    let half = 100_000;
    let begun = |adb: &mut Adb, name: &str| {
        let read = adb.read(&at(name), 0, half, &stop()).unwrap();
        assert_eq!(read, vec![1; half], "{name}");
    };
    let read_on = |adb: &mut Adb, name: &str| adb.read(&at(name), half as u64, half, &stop());
    for name in ["to", "from", "removed", "made", "DCIM/in"] {
        std::fs::write(sdcard.join(name), vec![1; 2 * half]).unwrap();
    }
    std::fs::write(sdcard.join("other"), vec![2; 2 * half]).unwrap();
    // Replaced by another file.
    begun(&mut adb, "to");
    adb.rename(&at("other"), &at("to"), true, &stop()).unwrap();
    assert_eq!(read_on(&mut adb, "to"), Ok(vec![2; half]));
    // Moved away; another file comes in its place behind the program's back.
    begun(&mut adb, "from");
    adb.rename(&at("from"), &at("moved"), false, &stop())
        .unwrap();
    std::fs::write(sdcard.join("from"), vec![3; 2 * half]).unwrap();
    assert_eq!(read_on(&mut adb, "from"), Ok(vec![3; half]));
    // Deleted.
    begun(&mut adb, "removed");
    adb.remove(&at("removed"), false, &stop()).unwrap();
    std::fs::write(sdcard.join("removed"), vec![4; 2 * half]).unwrap();
    assert_eq!(read_on(&mut adb, "removed"), Ok(vec![4; half]));
    // Deleted behind the program's back, then written anew by it.
    begun(&mut adb, "made");
    std::fs::remove_file(sdcard.join("made")).unwrap();
    put(&mut adb, &at("made"), &vec![5; 2 * half]).unwrap();
    assert_eq!(read_on(&mut adb, "made"), Ok(vec![5; half]));
    // Its folder moved.
    begun(&mut adb, "DCIM/in");
    adb.rename(&at("DCIM"), &at("Pictures"), false, &stop())
        .unwrap();
    std::fs::create_dir(sdcard.join("DCIM")).unwrap();
    std::fs::write(sdcard.join("DCIM/in"), vec![6; 2 * half]).unwrap();
    assert_eq!(read_on(&mut adb, "DCIM/in"), Ok(vec![6; half]));
}

/// A file that was never begun is not deleted when it is given up: the one there already stays.
#[test]
fn a_file_refused_and_given_up_leaves_the_one_there() {
    let (root, played, mut adb) = phone(NEW);
    let (path, file) = (
        "/Internal storage/DCIM/a.jpg",
        root.path().join("sdcard/DCIM/a.jpg"),
    );
    assert_eq!(adb.make(path, 3, None, &stop()), Err(Fault::Exists));
    asked(&played);
    adb.abort(path);
    assert_eq!(adb.finish(path), Err(Fault::Gone));
    assert_eq!(adb.append(path, b"new".to_vec()), Err(Fault::Gone));
    assert!(asked(&played).is_empty(), "nothing is asked of the phone");
    assert_eq!(std::fs::read(&file).unwrap(), b"Hello phone!");
}

/// A link's file read from its middle ends where the file it leads to ends, not where the link's own
/// size says; Esc stops a read before anything is asked.
#[test]
fn a_file_read_through_a_link_ends_with_the_file() {
    let (_root, played, mut adb) = phone(NEW);
    played.with(|phone| {
        (phone.links).insert("/f".to_string(), "/system/bin/sh".to_string());
    });
    let path = "/File system/f";
    assert_eq!(adb.read(path, 2, 100, &stop()), Ok(b"ell".to_vec()));
    assert_eq!(adb.read(path, 0, 100, &stop()), Ok(b"shell".to_vec()));
    let stopped = stop();
    stopped.set();
    asked(&played);
    assert_eq!(adb.read(path, 1, 100, &stopped), Err(Fault::Cancelled));
}

/// A move between the storages, or from a storage to the file system, is the program's to copy; nothing
/// is moved by the phone.
#[test]
fn a_move_between_storages_is_left_to_the_program() {
    let (root, played, mut adb) = phone(NEW);
    for (from, to) in [
        ("/Internal storage/DCIM", "/Card 1A2B-3C4D/DCIM"),
        ("/Internal storage/DCIM", "/File system/DCIM"),
        ("/File system/system", "/Internal storage/system"),
    ] {
        asked(&played);
        let moved = adb.rename(from, to, false, &stop());
        assert_eq!(moved, Err(Fault::Unsupported), "{from} {to}");
        let mv = asked(&played)
            .into_iter()
            .filter(|one| one.starts_with("mv"));
        assert_eq!(mv.count(), 0, "{from} {to}");
    }
    assert!(root.path().join("sdcard/DCIM/a.jpg").exists());
    assert!(root.path().join("system/bin/sh").exists());
}

/// A server that hangs holds nobody long: its phones are not there.
#[test]
fn a_server_that_hangs_is_not_waited_for() {
    let (_root, played, _adb) = phone(NEW);
    played.with(|phone| phone.hung = true);
    let since = std::time::Instant::now();
    assert!(super::found(Server::at(played.port)).is_empty());
    assert!(since.elapsed() < Duration::from_secs(10));
}
