//! Against `mtp-rs`'s virtual phone: its storages are folders on the disk, all the rest is the protocol's.

use std::fs::File;
use std::path::Path;

use mtp_rs::virtual_device::{
    VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device,
};

use super::*;

/// 2024-07-01 12:00:00 UTC.
const SUMMER: u64 = 1_719_835_200;

/// A phone of one storage with `DCIM/Camera/a.jpg` (12 bytes), `DCIM/big.bin` and `.nomedia`.
pub(super) fn filled() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let camera = folder.path().join("DCIM").join("Camera");
    std::fs::create_dir_all(&camera).unwrap();
    std::fs::write(camera.join("a.jpg"), b"Hello phone!").unwrap();
    std::fs::write(folder.path().join("DCIM").join("big.bin"), big()).unwrap();
    std::fs::write(folder.path().join(".nomedia"), b"").unwrap();
    let dated = File::options().write(true).open(camera.join("a.jpg"));
    (dated.unwrap())
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(SUMMER))
        .unwrap();
    folder
}

/// Bytes past one piece read ahead, each place its own.
pub(super) fn big() -> Vec<u8> {
    let numbers = 0..u32::try_from(AHEAD / 4 + 1000).unwrap();
    numbers.flat_map(u32::to_le_bytes).collect()
}

pub(super) fn config(serial: &str, storages: &[(&str, &Path)]) -> VirtualDeviceConfig {
    let storage = |(name, folder): &(&str, &Path)| VirtualStorageConfig {
        description: name.to_string(),
        capacity: 64 << 30,
        backing_dir: folder.to_path_buf(),
        read_only: false,
    };
    VirtualDeviceConfig {
        manufacturer: "Google".to_string(),
        model: "Pixel 7".to_string(),
        serial: serial.to_string(),
        storages: storages.iter().map(storage).collect(),
        watch_backing_dirs: false,
        ..VirtualDeviceConfig::default()
    }
}

pub(super) fn phone(config: VirtualDeviceConfig) -> Mtp {
    Mtp::of(wait(MtpDevice::builder().open_virtual(config)).unwrap())
}

pub(super) fn names(items: &[Item]) -> Vec<&str> {
    let mut names: Vec<&str> = items.iter().map(|item| item.name.as_str()).collect();
    names.sort_unstable();
    names
}

pub(super) fn read_all(phone: &mut Mtp, path: &str, piece: usize) -> Vec<u8> {
    let mut data = Vec::new();
    loop {
        let offset = data.len() as u64;
        let part = phone.read(path, offset, piece, &Stop::default()).unwrap();
        if part.is_empty() {
            return data;
        }
        data.extend(part);
    }
}

#[test]
fn a_phone_connected_is_found_and_opened() {
    let folder = filled();
    let known = register_virtual_device(&config("nc-found", &[("Internal", folder.path())]));
    let found = connected().unwrap();
    if !has_usb() {
        assert!(found.is_empty(), "no USB, no error either");
        return unregister_virtual_device(known.location_id);
    }
    let ours = found.iter().find(|found| found.key.ends_with(":nc-found"));
    let ours = ours.expect("the phone is listed");
    assert_eq!(ours.name, "Google Pixel 7");
    let mut opened = (ours.open)().expect("it is opened");
    unregister_virtual_device(known.location_id);
    assert_eq!(opened.facts().serial, "nc-found");
    let storages = opened.list("/", &Stop::default()).unwrap();
    assert_eq!(names(&storages), ["Internal"]);
    let gone = (ours.open)().err().expect("it is unplugged");
    assert_eq!(gone, Fault::Gone);
}

#[test]
fn its_storages_folders_and_files_are_listed() {
    let (one, two) = (filled(), tempfile::tempdir().unwrap());
    let storages = [("SD/card", one.path()), ("SD/card", two.path())];
    let mut phone = phone(config("nc-list", &storages));
    let stop = Stop::default();
    let top = phone.list("/", &stop).unwrap();
    assert_eq!(names(&top), ["SD_card", "SD_card (2)"]);
    assert!(top[0].folder && top[0].note.contains("64.0 GB"), "{top:?}");
    let items = phone.list("/SD_card/", &stop).unwrap();
    assert_eq!(names(&items), [".nomedia", "DCIM"]);
    assert!(phone.list("/SD_card (2)", &stop).unwrap().is_empty());
    let hidden = items.iter().find(|item| item.name == ".nomedia").unwrap();
    assert!(hidden.entry().hidden && !hidden.folder);
    let items = phone.list("/SD_card/DCIM", &stop).unwrap();
    assert_eq!(names(&items), ["Camera", "big.bin"]);
    let missing = phone.list("/SD_card/none", &stop);
    assert_eq!(missing, Err(Fault::NotFound));
    assert_eq!(phone.list("/None", &stop), Err(Fault::NotFound));
    let file = phone.list("/SD_card/.nomedia", &stop);
    assert_eq!(file, Err(Fault::NotFound), "a file is no folder");
}

#[test]
fn a_deep_file_is_told_of_with_no_folder_listed_before() {
    let folder = filled();
    let mut phone = phone(config("nc-deep", &[("Internal", folder.path())]));
    let stop = Stop::default();
    let item = phone.stat("/Internal/DCIM/Camera/a.jpg", &stop).unwrap();
    assert_eq!(
        (item.name.as_str(), item.size, item.folder),
        ("a.jpg", 12, false)
    );
    assert!(item.modified.is_some());
    assert!(phone.stat("/Internal", &stop).unwrap().folder);
    let none = phone.stat("/Internal/DCIM/Camera/b.jpg", &stop);
    assert_eq!(none, Err(Fault::NotFound));
}

#[test]
fn a_file_is_read_whole_in_pieces_from_any_place() {
    let folder = filled();
    for partly in [true, false] {
        let mut phone = phone(VirtualDeviceConfig {
            supports_partial_object: partly,
            supports_partial_object_64: partly,
            ..config("nc-read", &[("Internal", folder.path())])
        });
        let path = "/Internal/DCIM/big.bin";
        assert!(read_all(&mut phone, path, 1 << 20) == big(), "{partly}");
        let stop = Stop::default();
        let last = phone
            .read(path, big().len() as u64 - 4, 100, &stop)
            .unwrap();
        assert_eq!(
            last,
            (u32::try_from(AHEAD / 4 + 999).unwrap()).to_le_bytes()
        );
        let first = phone.read(path, 4, 4, &stop).unwrap();
        assert_eq!(first, 1u32.to_le_bytes());
        // Another file between, then the first again.
        assert_eq!(
            read_all(&mut phone, "/Internal/DCIM/Camera/a.jpg", 5),
            b"Hello phone!"
        );
        assert_eq!(phone.read(path, 8, 4, &stop).unwrap(), 2u32.to_le_bytes());
        assert!(read_all(&mut phone, "/Internal/.nomedia", 5).is_empty());
        let temporary = phone
            .whole
            .as_ref()
            .map(|whole| whole.scratch.path().to_path_buf());
        assert_eq!(temporary.is_some(), !partly);
        drop(phone);
        assert!(
            temporary.is_none_or(|path| !path.exists()),
            "nothing is left"
        );
    }
}

/// Android gives its files new handles: one kept is found again by the folders read anew.
#[test]
fn a_handle_the_phone_knows_no_more_is_found_again() {
    let folder = filled();
    let mut phone = phone(config("nc-stale", &[("Internal", folder.path())]));
    let stop = Stop::default();
    let path = "/Internal/DCIM/Camera/a.jpg";
    phone.stat(path, &stop).unwrap();
    for entries in phone.folders.values_mut() {
        for known in entries {
            known.handle = ObjectHandle(0x00FF_FFF0);
        }
    }
    assert_eq!(phone.read(path, 0, 100, &stop).unwrap(), b"Hello phone!");
    for entries in phone.folders.values_mut() {
        for known in entries {
            known.handle = ObjectHandle(0x00FF_FFF0);
        }
    }
    let camera = phone.list("/Internal/DCIM/Camera", &stop).unwrap();
    assert_eq!(names(&camera), ["a.jpg"]);
}

/// An object the phone will not describe is shown: a copy of its folder is told not to be whole.
#[test]
fn an_object_not_described_is_shown_as_unreadable() {
    let folder = filled();
    let mut phone = phone(VirtualDeviceConfig {
        undescribable_objects: vec!["DCIM/big.bin".to_string()],
        supports_object_prop_list: false,
        ..config("nc-mute", &[("Internal", folder.path())])
    });
    let items = phone.list("/Internal/DCIM", &Stop::default()).unwrap();
    assert_eq!(names(&items), ["(unreadable)", "Camera"]);
}

#[test]
fn a_listing_stops_at_esc() {
    let folder = filled();
    let mut phone = phone(config("nc-stop", &[("Internal", folder.path())]));
    let stop = Stop::default();
    stop.set();
    assert_eq!(phone.list("/Internal", &stop), Err(Fault::Cancelled));
    assert!(phone.folders.is_empty(), "nothing half read is kept");
}

#[test]
fn only_the_folders_on_the_way_are_kept_when_there_are_many() {
    let folder = tempfile::tempdir().unwrap();
    for number in 0..MOST_FOLDERS + 5 {
        std::fs::create_dir_all(folder.path().join(format!("a/b{number}"))).unwrap();
    }
    let mut phone = phone(config("nc-many", &[("Internal", folder.path())]));
    let stop = Stop::default();
    for number in 0..MOST_FOLDERS + 5 {
        let listed = phone.list(&format!("/Internal/a/b{number}"), &stop);
        assert!(listed.unwrap().is_empty());
        assert!(phone.folders.len() <= MOST_FOLDERS);
    }
    assert!(phone.folders.contains_key("/Internal/a"));
}

#[test]
fn a_date_with_no_zone_is_the_computers_on_its_own_day() {
    // A zone an hour further from the last Sunday of March to that of October 2024.
    let zone = |seconds: i64| match seconds {
        1_711_846_800..1_729_990_800 => 7200,
        _ => 3600,
    };
    let at = |date: DateTime| {
        let moment = moment(&date, zone).unwrap();
        moment
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    };
    let summer = DateTime::new(2024, 7, 1, 14, 0, 0).unwrap();
    assert_eq!(at(summer), SUMMER);
    let winter = DateTime::new(2024, 12, 1, 13, 0, 0).unwrap();
    assert_eq!(at(winter), 1_733_054_400);
    let told = summer.with_offset(UtcOffset::UTC);
    assert_eq!(at(told), SUMMER + 7200, "its own zone holds");
    let old = DateTime::new(1950, 1, 1, 0, 0, 0).unwrap();
    assert_eq!(moment(&old, zone), None);
}

#[test]
fn a_phone_is_called_by_its_maker_and_model() {
    assert_eq!(device_name("Google", "Pixel 7"), "Google Pixel 7");
    assert_eq!(device_name("samsung", "SAMSUNG_Android"), "SAMSUNG_Android");
    assert_eq!(device_name("", "Pixel 7"), "Pixel 7");
    assert_eq!(device_name("Xiaomi", ""), "Xiaomi");
    assert_eq!(device_name(" ", " "), "");
}

#[test]
fn sizes_are_told_as_people_read_them() {
    assert_eq!(crate::phone::size_text(0), "0.0 KB");
    assert_eq!(crate::phone::size_text(1536), "1.5 KB");
    assert_eq!(crate::phone::size_text(64 << 30), "64.0 GB");
    assert_eq!(
        crate::phone::size_text((118 << 30) + (205 << 20)),
        "118.2 GB"
    );
    assert_eq!(crate::phone::size_text(3 << 50), "3072.0 TB");
}
