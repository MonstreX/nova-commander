use std::fs::File;
use std::time::{Duration, SystemTime};

use mtp_rs::virtual_device::{VirtualDeviceConfig, force_partial_read_caps};

use super::super::tests::{big, config, filled, phone, read_all};
use super::*;
use crate::phone::Phone;

/// A phone of `serial` that gives parts of files, or only whole ones.
fn partly(serial: &str, folder: &std::path::Path, partly: bool) -> Mtp {
    phone(VirtualDeviceConfig {
        supports_partial_object: partly,
        supports_partial_object_64: partly,
        ..config(serial, &[("Internal", folder)])
    })
}

/// `data` written over `file`, dated `seconds` after 2024-07-01.
fn rewrite(file: &std::path::Path, data: &[u8], seconds: u64) {
    std::fs::write(file, data).unwrap();
    let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_719_835_200 + seconds);
    let opened = File::options().write(true).open(file).unwrap();
    opened.set_modified(date).unwrap();
}

/// A phone that gives fewer bytes than asked in the middle of a file is asked on: a read is as long as
/// asked for, the copy never takes it for the file's end.
#[test]
fn a_piece_the_phone_cuts_short_is_read_on_to_the_length_asked() {
    let folder = filled();
    let mut phone = partly("nc-cut", folder.path(), true);
    let (path, stop) = ("/Internal/DCIM/big.bin", Stop::default());
    assert!(force_partial_read_caps("nc-cut", vec![10, 3]));
    let read = phone.read(path, 0, 100, &stop).unwrap();
    assert!(read == big()[..100], "{} bytes", read.len());
    let next = phone.read(path, 100, 50, &stop).unwrap();
    assert!(next == big()[100..150], "{} bytes", next.len());
    let from = AHEAD as u64 + 8;
    assert!(force_partial_read_caps("nc-cut", vec![7]));
    let far = phone.read(path, from, 3000, &stop).unwrap();
    assert!(far == big()[from as usize..from as usize + 3000]);
}

/// A phone that gives nothing of a file where it has more bytes fails the read: nothing is taken for the
/// file's end, and the phone is not asked on and on.
#[test]
fn a_phone_that_gives_nothing_of_a_file_fails_the_read() {
    let folder = filled();
    let mut phone = partly("nc-stall", folder.path(), true);
    let (path, stop) = ("/Internal/DCIM/big.bin", Stop::default());
    for offset in [0, 8, AHEAD as u64 + 8] {
        assert!(force_partial_read_caps("nc-stall", vec![0; 20]));
        let read = phone.read(path, offset, 100, &stop);
        assert_eq!(read, Err(no_data()), "{offset}");
    }
    assert!(force_partial_read_caps("nc-stall", Vec::new()));
    assert_eq!(phone.read(path, 8, 4, &stop).unwrap(), 2u32.to_le_bytes());
}

/// A file read from its beginning again is read anew, by parts or whole: one of the same size may have
/// other bytes since, another file of the same size and date has its own.
#[test]
fn a_file_changed_since_it_was_read_is_never_given_from_before() {
    for partial in [true, false] {
        let folder = filled();
        let camera = folder.path().join("DCIM/Camera");
        rewrite(&camera.join("a.jpg"), b"Hello phone!", 0);
        rewrite(&camera.join("b.jpg"), b"Other photo.", 0);
        let mut phone = partly("nc-changed", folder.path(), partial);
        let path = "/Internal/DCIM/Camera/a.jpg";
        assert_eq!(read_all(&mut phone, path, 5), b"Hello phone!");
        let other = read_all(&mut phone, "/Internal/DCIM/Camera/b.jpg", 5);
        assert_eq!(other, b"Other photo.", "{partial}: another file's own");
        assert_eq!(read_all(&mut phone, path, 5), b"Hello phone!");
        rewrite(&camera.join("a.jpg"), b"Hello again!", 60);
        let read = read_all(&mut phone, path, 5);
        assert_eq!(read, b"Hello again!", "{partial}: of the same size");
    }
}

/// A file that has fewer bytes than its folder told when it was read ends where the phone says it does
/// now, read from its middle too.
#[test]
fn a_file_shrunk_since_its_folder_was_read_ends_where_the_phone_says() {
    let folder = filled();
    let mut phone = partly("nc-shrunk", folder.path(), true);
    let stop = Stop::default();
    let path = "/Internal/DCIM/Camera/a.jpg";
    assert_eq!(phone.stat(path, &stop).unwrap().size, 12);
    std::fs::write(folder.path().join("DCIM/Camera/a.jpg"), b"Hello").unwrap();
    assert_eq!(phone.read(path, 2, 100, &stop).unwrap(), b"llo");
    assert_eq!(phone.stat(path, &stop).unwrap().size, 5);
}

/// A phone that gives only whole files and gives less of one than it told of fails the read: the copy
/// never takes what came for all of it.
#[test]
fn a_whole_file_shorter_than_told_fails_the_read() {
    let folder = filled();
    let mut phone = partly("nc-whole-short", folder.path(), false);
    let stop = Stop::default();
    let path = "/Internal/DCIM/Camera/a.jpg";
    assert_eq!(phone.stat(path, &stop).unwrap().size, 12);
    std::fs::write(folder.path().join("DCIM/Camera/a.jpg"), b"Hello").unwrap();
    assert_eq!(phone.read(path, 3, 100, &stop), Err(no_data()));
    assert!(phone.whole.is_none(), "nothing kept of it");
    assert_eq!(read_all(&mut phone, path, 100), b"Hello", "read anew");
}

/// A folder is no file to read, and Esc stops a read before the phone is asked for its bytes.
#[test]
fn neither_a_folder_nor_a_read_stopped_is_read() {
    for partial in [true, false] {
        let folder = filled();
        let mut phone = partly("nc-no-read", folder.path(), partial);
        let stop = Stop::default();
        let folder_read = phone.read("/Internal/DCIM", 0, 10, &stop);
        assert_eq!(folder_read, Err(Fault::Unsupported), "{partial}");
        let path = "/Internal/DCIM/big.bin";
        phone.stat(path, &stop).unwrap();
        stop.set();
        assert_eq!(phone.read(path, 0, 10, &stop), Err(Fault::Cancelled));
        assert!(
            phone.whole.is_none(),
            "{partial}: nothing half read is kept"
        );
    }
}

/// A piece kept from a read elsewhere in the file ends before what is asked: the rest is read, the copy
/// never takes the piece's end for the file's.
#[test]
fn a_piece_kept_is_never_taken_for_the_files_end() {
    let folder = filled();
    let mut phone = phone(config("nc-short", &[("Internal", folder.path())]));
    let (path, stop) = ("/Internal/DCIM/big.bin", Stop::default());
    // A viewer's read in the middle keeps the piece from there.
    assert_eq!(phone.read(path, 4, 4, &stop).unwrap(), 1u32.to_le_bytes());
    let from = AHEAD - 10;
    let read = phone.read(path, from as u64, 100, &stop).unwrap();
    assert!(read == big()[from..from + 100], "{} bytes", read.len());
    let end = big().len() - 30;
    let last = phone.read(path, end as u64, 100, &stop).unwrap();
    assert!(last == big()[end..], "fewer only at the end");
}

/// A file that grew since its folder was read is read whole: its end is where the phone says it is now.
#[test]
fn a_file_grown_since_its_folder_was_read_is_read_whole() {
    for partly in [true, false] {
        let folder = filled();
        let mut phone = phone(VirtualDeviceConfig {
            supports_partial_object: partly,
            supports_partial_object_64: partly,
            ..config("nc-grown", &[("Internal", folder.path())])
        });
        let path = "/Internal/DCIM/Camera/a.jpg";
        assert_eq!(read_all(&mut phone, path, 5), b"Hello phone!");
        let file = folder.path().join("DCIM/Camera/a.jpg");
        std::fs::write(&file, b"Hello phone! It has grown.").unwrap();
        let read = read_all(&mut phone, path, 5);
        assert_eq!(read, b"Hello phone! It has grown.", "{partly}");
        let item = phone.stat(path, &Stop::default()).unwrap();
        assert_eq!(item.size, 26, "the folder kept is told of it");
    }
}

/// One the phone does not describe may be anything, a folder even: it is neither copied nor changed.
#[test]
fn an_object_not_described_is_neither_read_nor_changed() {
    let folder = filled();
    let mut phone = phone(VirtualDeviceConfig {
        undescribable_objects: vec!["DCIM/big.bin".to_string()],
        supports_object_prop_list: false,
        ..config("nc-mute-read", &[("Internal", folder.path())])
    });
    let stop = Stop::default();
    let items = phone.list("/Internal/DCIM", &stop).unwrap();
    let mute = items
        .iter()
        .find(|item| item.name == "(unreadable)")
        .unwrap();
    assert!(mute.note.contains("nothing"), "{mute:?}");
    let path = "/Internal/DCIM/(unreadable)";
    assert!(matches!(
        phone.read(path, 0, 10, &stop),
        Err(Fault::Other(_))
    ));
    // Not even from its middle, where a size never told would make it end at once.
    for offset in [0, 5] {
        let read = phone.read(path, offset, 10, &stop);
        assert_eq!(read, Err(Fault::not_told()), "{offset}");
    }
    assert!(phone.remove(path, false, &stop).is_err());
    assert!(phone.remove(path, true, &stop).is_err());
    let renamed = phone.rename(path, "/Internal/DCIM/b.bin", false, &stop);
    assert!(renamed.is_err());
    let replaced = phone.rename("/Internal/DCIM/Camera/a.jpg", path, true, &stop);
    assert!(replaced.is_err());
    assert!(folder.path().join("DCIM/big.bin").exists());
    assert!(folder.path().join("DCIM/Camera/a.jpg").exists());
}
