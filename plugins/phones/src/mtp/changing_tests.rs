use std::path::{Path, PathBuf};

use mtp_rs::virtual_device::VirtualDeviceConfig;

use super::*;
use crate::mtp::tests::{config, filled, names, phone, read_all};
use crate::phone::Phone;

fn seconds(path: PathBuf) -> u64 {
    let modified = std::fs::metadata(path).unwrap().modified().unwrap();
    modified.duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn put(phone: &mut Mtp, path: &str, data: &[u8]) {
    let size = data.len() as u64;
    phone.make(path, size, None, &Stop::default()).unwrap();
    phone.append(path, data.to_vec()).unwrap();
    phone.finish(path).unwrap();
}

fn listed(phone: &mut Mtp, path: &str) -> Vec<String> {
    let items = phone.list(path, &Stop::default()).unwrap();
    names(&items).into_iter().map(str::to_string).collect()
}

fn one(serial: &str, folder: &Path) -> Mtp {
    phone(config(serial, &[("Internal", folder)]))
}

#[test]
fn a_file_is_sent_with_its_date_and_is_listed_at_once() {
    let folder = filled();
    let mut phone = one("nc-send", folder.path());
    let stop = Stop::default();
    let path = "/Internal/DCIM/new.bin";
    let data: Vec<u8> = (0..3_000_000u32).map(|one| one.to_le_bytes()[0]).collect();
    let day = UNIX_EPOCH + std::time::Duration::from_secs(1_719_835_200);
    assert_eq!(phone.stat(path, &stop), Err(Fault::NotFound));
    phone
        .make(path, data.len() as u64, Some(day), &stop)
        .unwrap();
    for piece in data.chunks(1 << 20) {
        phone.append(path, piece.to_vec()).unwrap();
    }
    phone.finish(path).unwrap();
    let disk = folder.path().join("DCIM").join("new.bin");
    assert!(std::fs::read(&disk).unwrap() == data);
    // The virtual phone's clock is UTC, the computer's its own.
    let zone = zone_offset(1_719_835_200);
    assert_eq!(seconds(disk).cast_signed(), 1_719_835_200 + zone);
    let item = phone.stat(path, &stop).unwrap();
    assert_eq!((item.size, item.modified), (3_000_000, Some(day)));
    assert!(read_all(&mut phone, path, 1 << 20) == data);
    put(&mut phone, "/Internal/empty", b"");
    assert_eq!(std::fs::read(folder.path().join("empty")).unwrap(), b"");
    let again = phone.make("/Internal/DCIM/NEW.bin", 1, None, &stop);
    assert_eq!(again, Err(Fault::Exists), "in whatever case");
    assert_eq!(
        phone.make("/Internal", 1, None, &stop),
        Err(Fault::Unsupported)
    );
}

/// While the phone takes a file in one piece a folder read before is shown, the rest says it is busy.
#[test]
fn a_phone_taking_a_file_shows_what_it_showed() {
    let folder = filled();
    let mut phone = phone(VirtualDeviceConfig {
        supports_edit_objects: false,
        ..config("nc-busy", &[("Internal", folder.path())])
    });
    let stop = Stop::default();
    listed(&mut phone, "/");
    let before = listed(&mut phone, "/Internal");
    let path = "/Internal/new";
    phone.make(path, 4, None, &stop).unwrap();
    phone.append(path, b"ab".to_vec()).unwrap();
    assert_eq!(listed(&mut phone, "/"), ["Internal"]);
    assert_eq!(listed(&mut phone, "/Internal"), before);
    assert_eq!(phone.list("/Internal/DCIM", &stop), Err(Fault::Busy));
    let other = phone.make("/Internal/other", 1, None, &stop);
    assert_eq!(other, Err(Fault::Busy));
    let folder_made = phone.make_folder("/Internal/more", &stop);
    assert_eq!(folder_made, Err(Fault::Busy));
    assert_eq!(
        phone.remove("/Internal/.nomedia", false, &stop),
        Err(Fault::Busy)
    );
    let renamed = phone.rename("/Internal/.nomedia", "/Internal/x", false, &stop);
    assert_eq!(renamed, Err(Fault::Busy));
    phone.append(path, b"cd".to_vec()).unwrap();
    phone.finish(path).unwrap();
    assert_eq!(read_all(&mut phone, path, 100), b"abcd");
    assert!(phone.list("/Internal/DCIM", &stop).is_ok());
}

#[test]
fn a_file_given_up_or_of_another_length_is_not_left() {
    let folder = filled();
    for windowed in [true, false] {
        let mut phone = phone(VirtualDeviceConfig {
            supports_edit_objects: windowed,
            ..config("nc-half", &[("Internal", folder.path())])
        });
        let stop = Stop::default();
        let path = "/Internal/new";
        let begin = |phone: &mut Mtp| {
            phone.make(path, 4, None, &stop).unwrap();
            phone.append(path, b"ab".to_vec()).unwrap();
        };
        begin(&mut phone);
        phone.abort(path);
        begin(&mut phone);
        assert_eq!(phone.finish(path), Err(Fault::Changed));
        begin(&mut phone);
        assert_eq!(phone.append(path, b"cde".to_vec()), Err(Fault::Changed));
        assert_eq!(phone.append(path, b"c".to_vec()), Err(Fault::Gone));
        assert!(!folder.path().join("new").exists(), "{windowed}");
        assert_eq!(listed(&mut phone, "/Internal"), [".nomedia", "DCIM"]);
        put(&mut phone, "/Internal/kept", b"kept");
        phone.remove("/Internal/kept", false, &stop).unwrap();
    }
}

#[test]
fn folders_are_made_and_deleted_only_empty() {
    let folder = filled();
    let mut phone = one("nc-dirs", folder.path());
    let stop = Stop::default();
    phone.make_folder("/Internal/New", &stop).unwrap();
    phone.make_folder("/Internal/New/Inner", &stop).unwrap();
    assert!(folder.path().join("New/Inner").is_dir());
    let again = phone.make_folder("/Internal/new", &stop);
    assert_eq!(again, Err(Fault::Exists));
    put(&mut phone, "/Internal/New/Inner/a", b"a");
    let full = phone.remove("/Internal/New/Inner", true, &stop);
    assert_eq!(full, Err(Fault::NotEmpty));
    // What came behind the plugin's back counts.
    let as_file = phone.remove("/Internal/New/Inner", false, &stop);
    assert_eq!(
        as_file,
        Err(Fault::Unsupported),
        "a folder is never deleted as a file"
    );
    phone.remove("/Internal/New/Inner/a", false, &stop).unwrap();
    phone.remove("/Internal/New/Inner", true, &stop).unwrap();
    phone.remove("/Internal/New", true, &stop).unwrap();
    assert!(!folder.path().join("New").exists());
    assert_eq!(listed(&mut phone, "/Internal"), [".nomedia", "DCIM"]);
    assert_eq!(
        phone.remove("/Internal", true, &stop),
        Err(Fault::Unsupported)
    );
    let gone = phone.remove("/Internal/New", true, &stop);
    assert_eq!(gone, Err(Fault::NotFound));
}

#[test]
fn entries_are_renamed_and_moved() {
    let folder = filled();
    let mut phone = one("nc-move", folder.path());
    let stop = Stop::default();
    let camera = "/Internal/DCIM/Camera";
    let rename =
        |phone: &mut Mtp, from: &str, to: &str, replace| phone.rename(from, to, replace, &stop);
    rename(
        &mut phone,
        &format!("{camera}/a.jpg"),
        &format!("{camera}/b.jpg"),
        false,
    )
    .unwrap();
    assert_eq!(listed(&mut phone, camera), ["b.jpg"]);
    // Only the case: no other file is in the way.
    rename(
        &mut phone,
        &format!("{camera}/b.jpg"),
        &format!("{camera}/B.jpg"),
        false,
    )
    .unwrap();
    // Another folder and another name at once.
    rename(
        &mut phone,
        &format!("{camera}/B.jpg"),
        "/Internal/c.jpg",
        false,
    )
    .unwrap();
    assert_eq!(
        listed(&mut phone, "/Internal"),
        [".nomedia", "DCIM", "c.jpg"]
    );
    assert_eq!(
        read_all(&mut phone, "/Internal/c.jpg", 100),
        b"Hello phone!"
    );
    // A folder with all that is in it.
    rename(&mut phone, "/Internal/DCIM", "/Internal/Pictures", false).unwrap();
    assert_eq!(
        listed(&mut phone, "/Internal/Pictures"),
        ["Camera", "big.bin"]
    );
    let old = phone.list("/Internal/DCIM", &stop);
    assert_eq!(old, Err(Fault::NotFound));
    let storage = rename(&mut phone, "/Internal", "/Other", false);
    assert_eq!(storage, Err(Fault::Unsupported));
}

#[test]
fn a_file_is_replaced_only_when_asked_and_whole() {
    let folder = filled();
    let mut phone = one("nc-over", folder.path());
    let stop = Stop::default();
    let (new, old) = ("/Internal/.new.nc-tmp", "/Internal/DCIM/Camera/a.jpg");
    put(&mut phone, new, b"new one");
    assert_eq!(phone.rename(new, old, false, &stop), Err(Fault::Exists));
    let folder_over = phone.rename(new, "/Internal/DCIM", true, &stop);
    assert_eq!(folder_over, Err(Fault::Exists));
    phone.rename(new, old, true, &stop).unwrap();
    assert_eq!(read_all(&mut phone, old, 100), b"new one");
    assert_eq!(listed(&mut phone, "/Internal/DCIM/Camera"), ["a.jpg"]);
    assert_eq!(listed(&mut phone, "/Internal"), [".nomedia", "DCIM"]);
    let disk = folder.path().join("DCIM").join("Camera");
    assert_eq!(
        std::fs::read_dir(disk).unwrap().count(),
        1,
        "nothing is left aside"
    );
}

#[test]
fn a_phone_that_renames_nothing_says_so_before_anything_is_changed() {
    let (folder, card) = (filled(), tempfile::tempdir().unwrap());
    let mut phone = phone(VirtualDeviceConfig {
        supports_rename: false,
        ..config(
            "nc-fixed",
            &[("Internal", folder.path()), ("Card", card.path())],
        )
    });
    let stop = Stop::default();
    put(&mut phone, "/Internal/new", b"new");
    put(&mut phone, "/Internal/DCIM/new", b"old");
    let mut refused = |from: &str, to: &str| {
        let answer = phone.rename(from, to, true, &stop);
        assert_eq!(answer, Err(Fault::Unsupported), "{from} {to}");
    };
    refused("/Internal/new", "/Internal/other");
    refused("/Internal/new", "/Internal/DCIM/new");
    refused("/Internal/new", "/Card/new");
    phone.remove("/Internal/DCIM/new", false, &stop).unwrap();
    phone
        .rename("/Internal/new", "/Internal/DCIM/new", false, &stop)
        .unwrap();
    assert_eq!(read_all(&mut phone, "/Internal/DCIM/new", 100), b"new");
}

/// Android gave its folders new handles since they were read.
#[test]
fn a_file_is_sent_to_a_folder_of_a_new_handle() {
    let folder = filled();
    let mut phone = one("nc-rekey", folder.path());
    let stop = Stop::default();
    let spoil = |phone: &mut Mtp| {
        for known in phone.folders.values_mut().flatten() {
            known.handle = ObjectHandle(0x00FF_FFF0);
        }
    };
    phone.stat("/Internal/DCIM/Camera/a.jpg", &stop).unwrap();
    spoil(&mut phone);
    put(&mut phone, "/Internal/DCIM/Camera/new", b"new");
    assert!(folder.path().join("DCIM/Camera/new").exists());
    spoil(&mut phone);
    phone
        .make_folder("/Internal/DCIM/Camera/more", &stop)
        .unwrap();
    spoil(&mut phone);
    phone
        .remove("/Internal/DCIM/Camera/new", false, &stop)
        .unwrap();
    spoil(&mut phone);
    let (from, to) = ("/Internal/DCIM/Camera/a.jpg", "/Internal/DCIM/Camera/b.jpg");
    phone.rename(from, to, false, &stop).unwrap();
    assert_eq!(
        listed(&mut phone, "/Internal/DCIM/Camera"),
        ["b.jpg", "more"]
    );
}

/// One file goes to a phone at a time, whether the phone takes it in one piece or in windows: a second
/// one begun meanwhile is told the phone is busy, and goes once the first is there.
#[test]
fn one_file_goes_to_a_phone_at_a_time() {
    for windowed in [true, false] {
        let folder = filled();
        let mut phone = phone(VirtualDeviceConfig {
            supports_edit_objects: windowed,
            ..config("nc-one-file", &[("Internal", folder.path())])
        });
        let stop = Stop::default();
        listed(&mut phone, "/Internal");
        phone.make("/Internal/a", 4, None, &stop).unwrap();
        phone.append("/Internal/a", b"ab".to_vec()).unwrap();
        let second = phone.make("/Internal/b", 1, None, &stop);
        assert_eq!(second, Err(Fault::Busy), "{windowed}");
        phone.append("/Internal/a", b"cd".to_vec()).unwrap();
        phone.finish("/Internal/a").unwrap();
        put(&mut phone, "/Internal/b", b"b");
        assert_eq!(std::fs::read(folder.path().join("a")).unwrap(), b"abcd");
        assert_eq!(std::fs::read(folder.path().join("b")).unwrap(), b"b");
    }
}

/// A folder is asked of the phone again before it is deleted: what came into it behind the program's
/// back is never deleted with it.
#[test]
fn a_folder_with_what_came_since_it_was_read_is_not_deleted() {
    let folder = filled();
    let mut phone = one("nc-came", folder.path());
    let stop = Stop::default();
    phone.make_folder("/Internal/New", &stop).unwrap();
    assert!(listed(&mut phone, "/Internal/New").is_empty());
    std::fs::write(folder.path().join("New/photo.jpg"), b"photo").unwrap();
    mtp_rs::virtual_device::rescan_virtual_device("nc-came").unwrap();
    let removed = phone.remove("/Internal/New", true, &stop);
    assert_eq!(removed, Err(Fault::NotEmpty));
    assert!(folder.path().join("New/photo.jpg").exists());
}

/// A file to be replaced waits under another name; when the new one cannot take its place it gets its
/// own name back, and a name of the program's own found there before is never written over.
#[test]
fn a_file_replaced_is_never_lost_on_the_way() {
    let folder = filled();
    let mut phone = one("nc-aside", folder.path());
    let stop = Stop::default();
    put(&mut phone, "/Internal/x", b"old x");
    put(&mut phone, "/Internal/DCIM/y", b"new y");
    put(&mut phone, "/Internal/DCIM/x", b"other x");
    put(&mut phone, "/Internal/.nc-old-1", b"left before");
    // On its way to another folder it would have the new name in its own for a moment: taken there.
    let refused = phone.rename("/Internal/DCIM/y", "/Internal/x", true, &stop);
    assert_eq!(refused, Err(Fault::Unsupported));
    assert_eq!(std::fs::read(folder.path().join("x")).unwrap(), b"old x");
    assert_eq!(read_all(&mut phone, "/Internal/x", 100), b"old x");
    assert_eq!(
        std::fs::read(folder.path().join("DCIM/y")).unwrap(),
        b"new y"
    );
    phone
        .rename("/Internal/DCIM/x", "/Internal/x", true, &stop)
        .unwrap();
    assert_eq!(std::fs::read(folder.path().join("x")).unwrap(), b"other x");
    let left = std::fs::read(folder.path().join(".nc-old-1")).unwrap();
    assert_eq!(left, b"left before");
    assert_eq!(
        listed(&mut phone, "/Internal"),
        [".nc-old-1", ".nomedia", "DCIM", "x"]
    );
}

/// A move to another storage is copied by the program: the phone moves nothing between them.
#[test]
fn a_move_to_another_storage_is_left_to_the_program() {
    let (folder, card) = (filled(), tempfile::tempdir().unwrap());
    let mut phone = phone(config(
        "nc-storages",
        &[("Internal", folder.path()), ("Card", card.path())],
    ));
    let stop = Stop::default();
    for to in ["/Card/a.jpg", "/Card/DCIM/Camera/a.jpg"] {
        let moved = phone.rename("/Internal/DCIM/Camera/a.jpg", to, false, &stop);
        assert_eq!(moved, Err(Fault::Unsupported), "{to}");
    }
    assert!(folder.path().join("DCIM/Camera/a.jpg").exists());
    assert_eq!(std::fs::read_dir(card.path()).unwrap().count(), 0);
}

/// What was under a folder moved is not there any more, by the old path.
#[test]
fn nothing_is_found_under_a_folder_moved_away() {
    let folder = filled();
    let mut phone = one("nc-moved-away", folder.path());
    let stop = Stop::default();
    phone.stat("/Internal/DCIM/Camera/a.jpg", &stop).unwrap();
    phone
        .rename("/Internal/DCIM", "/Internal/Pictures", false, &stop)
        .unwrap();
    for gone in ["/Internal/DCIM/Camera", "/Internal/DCIM/Camera/a.jpg"] {
        assert_eq!(phone.stat(gone, &stop), Err(Fault::NotFound), "{gone}");
    }
    let moved = phone.stat("/Internal/Pictures/Camera/a.jpg", &stop);
    assert_eq!(moved.unwrap().size, 12);
}

#[test]
fn a_moment_is_written_as_the_phones_clock_shows_it() {
    let moment = UNIX_EPOCH + std::time::Duration::from_secs(1_719_835_200);
    let date = clock(moment, |_| 7200).unwrap();
    assert_eq!(Some(date), DateTime::new(2024, 7, 1, 14, 0, 0));
    assert_eq!(date.offset, None);
    let before = UNIX_EPOCH - std::time::Duration::from_secs(1);
    assert_eq!(clock(before, |_| 0), None);
}
