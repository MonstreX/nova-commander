//! A phone over MTP, its usual "File transfer" mode: through Windows' own driver (WPD) or over USB on
//! Linux, both by `mtp-rs` (ADR-0043 §2). The only module that names that crate.
//!
//! MTP has no paths, only handles in folders: a path is found by the folders' listings, kept as they were
//! read last. A handle the phone knows no more (Android gives its files new ones) is found again once.

mod changing;
mod reading;

use std::collections::HashMap;
use std::sync::{Arc, Once};
use std::time::{Duration, SystemTime};

use mtp_rs::{
    DateTime, Error, ListingItem, MtpDevice, MtpDeviceInfo, ObjectHandle, ObjectInfo, Storage,
    UtcOffset,
};
use nc_plugin_sdk::msg;
use nc_plugin_sdk::system::{keep_library_loaded, zone_offset};

use crate::names;
use crate::phone::{Facts, Fault, Item, Phone, Stop, free_of};
use crate::phones::Found;
use crate::waiting::wait;

use changing::Going;
use reading::{Ahead, Whole};

/// How much of a file is read at once: a request costs its 15-20 ms whatever it brings.
const AHEAD: usize = 4 << 20;
/// How many files have a piece read ahead: two copies and a viewer at once.
const MOST_AHEAD: usize = 3;
/// How many folders' listings are kept.
const MOST_FOLDERS: usize = 64;

impl From<Error> for Fault {
    fn from(error: Error) -> Self {
        match error {
            Error::NotFound | Error::StaleHandle => Self::NotFound,
            Error::AccessDenied => Self::Denied,
            Error::AlreadyExists => Self::Exists,
            Error::Unsupported => Self::Unsupported,
            Error::Cancelled => Self::Cancelled,
            Error::Busy => Self::Busy,
            Error::ExclusiveAccess => Self::Held,
            Error::PermissionDenied => Self::NoRights,
            Error::StorageFull => Self::Full,
            // A phone that does not answer is asked again over a new connection.
            Error::Disconnected
            | Error::DeviceReset
            | Error::NoDevice
            | Error::Timeout
            | Error::NoAnswer
            | Error::NoAnswerAfterData => Self::Gone,
            error => Self::Other(error.to_string()),
        }
    }
}

/// The phones connected in their "File transfer" mode.
pub fn connected() -> Result<Vec<Found>, Fault> {
    // The crate's threads (the USB events', Windows' driver's) never end: the plugin's library must
    // stay while they run.
    static KEEP: Once = Once::new();
    KEEP.call_once(|| {
        keep_library_loaded();
    });
    #[cfg(feature = "virtual-phone")]
    crate::virtual_phone::plug_in();
    if !has_usb() {
        return Ok(Vec::new());
    }
    let devices = MtpDevice::list_devices()?;
    Ok(devices.iter().map(found).collect())
}

/// A Linux with no USB at all (a container, WSL) has no phone; its list of devices is an error there.
fn has_usb() -> bool {
    !cfg!(target_os = "linux") || std::path::Path::new("/sys/bus/usb/devices").exists()
}

fn found(device: &MtpDeviceInfo) -> Found {
    let location = device.location_id;
    let known = device.serial_number.clone();
    let serial = known.clone().unwrap_or_default();
    Found {
        key: format!("mtp:{location:x}:{serial}"),
        name: device_name(
            device.manufacturer.as_deref().unwrap_or_default(),
            device.product.as_deref().unwrap_or_default(),
        ),
        serial,
        note: "MTP".to_string(),
        open: Arc::new(move || {
            Ok(Box::new(Mtp::open(location, known.as_deref())?) as Box<dyn Phone>)
        }),
    }
}

/// "Google Pixel 7": the maker's name before the product's, unless it is in it already.
fn device_name(maker: &str, product: &str) -> String {
    let (maker, product) = (maker.trim(), product.trim());
    if product.to_lowercase().contains(&maker.to_lowercase()) {
        return product.to_string();
    }
    format!("{maker} {product}").trim().to_string()
}

/// The moment a phone's date is. Android writes its clock's with no zone; the phone's is taken to be the
/// computer's, with the rules of the date's own day (a photo of the summer looked at in the winter).
fn moment(date: &DateTime, zone: impl Fn(i64) -> i64) -> Option<SystemTime> {
    let seconds = date.to_unix_seconds_with_fallback(UtcOffset::UTC)?;
    let seconds = match date.offset {
        Some(_) => seconds,
        None => {
            let near = seconds - zone(seconds);
            seconds - zone(near)
        }
    };
    let seconds = u64::try_from(seconds).ok()?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

/// An entry of a folder and the phone's handle of it.
#[derive(Debug, Clone)]
struct Known {
    item: Item,
    handle: ObjectHandle,
    /// Not told of by the phone: what it is, a folder even, is not known.
    mute: bool,
}

impl Known {
    /// It, unless the phone does not tell what it is: such a one is neither copied nor changed.
    fn described(self) -> Result<Self, Fault> {
        match self.mute {
            true => Err(Fault::not_told()),
            false => Ok(self),
        }
    }
}

/// What one storage is called and has.
struct Place {
    name: String,
    storage: Storage,
}

pub struct Mtp {
    device: MtpDevice,
    storages: Vec<Place>,
    folders: HashMap<String, Vec<Known>>,
    ahead: Vec<Ahead>,
    whole: Option<Whole>,
    /// The files on their way to the phone, by their paths.
    going: HashMap<String, Going>,
}

/// The moment a phone's date is, in the computer's zone.
fn dated(date: Option<DateTime>) -> Option<SystemTime> {
    moment(&date?, zone_offset)
}

/// The entries of a folder by the names shown.
fn known(listed: Vec<ListingItem>) -> Vec<Known> {
    let objects: Vec<(ObjectHandle, Option<ObjectInfo>)> = (listed.into_iter())
        .map(|one| match one {
            ListingItem::Object(object) => (object.handle, Some(object)),
            ListingItem::Skipped(skipped) => (skipped.handle, None),
        })
        .collect();
    // One the phone does not describe (Windows' driver: one with no name) is shown, and a copy of it
    // fails: so a copy of its folder is told not to be whole, and a move leaves it there.
    let raw = (objects.iter()).map(|(_, object)| {
        object
            .as_ref()
            .map_or("", |object| object.filename.as_str())
    });
    let names = names::unique(raw, msg!(Unnamed, "(unreadable)").text());
    (objects.into_iter().zip(names))
        .map(|((handle, object), name)| {
            let object = object.filter(|object| !object.filename.is_empty());
            let mute = object.is_none();
            let object = object.unwrap_or_default();
            let note = match mute {
                true => msg!(NoDetails, "the phone tells nothing of it").text(),
                false => "",
            };
            let item = Item {
                name,
                folder: object.is_folder(),
                size: object.size,
                modified: dated(object.modified),
                created: dated(object.created),
                note: note.to_string(),
                ..Item::default()
            };
            Known { item, handle, mute }
        })
        .collect()
}

impl Mtp {
    /// The phone `serial` at its USB place. Another may have been plugged in there since it was listed.
    fn open(location: u64, serial: Option<&str>) -> Result<Self, Fault> {
        let listed = MtpDevice::list_devices()?;
        let ours = |device: &&MtpDeviceInfo| device.location_id == location;
        match listed.iter().find(ours) {
            Some(device) if device.serial_number.as_deref() == serial => {}
            _ => return Err(Fault::Gone),
        }
        Ok(Self::of(wait(MtpDevice::open_by_location(location))?))
    }

    fn of(device: MtpDevice) -> Self {
        Self {
            device,
            storages: Vec::new(),
            folders: HashMap::new(),
            ahead: Vec::new(),
            whole: None,
            going: HashMap::new(),
        }
    }

    /// The storages as they are now: none until the phone is unlocked and its user agrees.
    fn read_storages(&mut self) -> Result<(), Fault> {
        self.free()?;
        let storages = wait(self.device.storages())?;
        let raw = storages.iter().map(|storage| {
            let info = storage.info();
            match info.description.trim() {
                "" => info.volume_identifier.as_str(),
                name => name,
            }
        });
        let names = names::unique(raw, msg!(Storage, "Storage").text());
        self.storages = (names.into_iter().zip(storages))
            .map(|(name, storage)| Place { name, storage })
            .collect();
        match self.storages.is_empty() {
            true => Err(Fault::Locked),
            false => Ok(()),
        }
    }

    fn storage_items(&self) -> Vec<Item> {
        let item = |place: &Place| {
            let info = place.storage.info();
            Item {
                note: free_of(info.free_space, info.total_capacity),
                free: Some(info.free_space),
                ..Item::folder(&place.name)
            }
        };
        self.storages.iter().map(item).collect()
    }

    /// The storage `path` is in, by its place in the list.
    fn storage_of(&mut self, path: &str) -> Result<usize, Fault> {
        let (name, _) = names::first(path).ok_or(Fault::NotFound)?;
        let find = |this: &Self| this.storages.iter().position(|place| place.name == name);
        if let Some(at) = find(self) {
            return Ok(at);
        }
        self.read_storages()?;
        find(self).ok_or(Fault::NotFound)
    }

    /// The entry at `path` as its folder was read last; read now when it was not yet.
    fn known(&mut self, path: &str, stop: &Stop) -> Result<Known, Fault> {
        let (parent, name) = names::entry(path);
        if !self.folders.contains_key(parent) {
            self.read_folder(parent, stop)?;
        }
        let entries = self.folders.get(parent).ok_or(Fault::NotFound)?;
        let exact = entries.iter().find(|known| known.item.name == name);
        // Android's storage tells no case apart: what is there under another one is in the way.
        let found = exact.or_else(|| {
            let name = name.to_lowercase();
            (entries.iter()).find(|known| known.item.name.to_lowercase() == name)
        });
        found.cloned().ok_or(Fault::NotFound)
    }

    /// The handle of the folder `path`; none for a storage's own top.
    fn folder_handle(&mut self, path: &str, stop: &Stop) -> Result<Option<ObjectHandle>, Fault> {
        if names::entry(path).0 == "/" {
            return Ok(None);
        }
        let known = self.known(path, stop)?;
        match known.item.folder {
            true => Ok(Some(known.handle)),
            false => Err(Fault::NotFound),
        }
    }

    /// The folder `path` asked of the phone and kept.
    fn read_folder(&mut self, path: &str, stop: &Stop) -> Result<(), Fault> {
        let handle = self.folder_handle(path, stop)?;
        let at = self.storage_of(path)?;
        stop.check()?;
        self.free()?;
        let mut listing = wait(self.storages[at].storage.list_objects_stream(handle))?;
        let mut listed = Vec::with_capacity(listing.total());
        while let Some(one) = wait(listing.next()) {
            stop.check()?;
            listed.push(one?);
        }
        if self.folders.len() >= MOST_FOLDERS {
            self.forget_others(path);
        }
        self.folders.insert(path.to_string(), known(listed));
        Ok(())
    }

    /// Only the folders on the way to `path` are kept.
    fn forget_others(&mut self, path: &str) {
        let above = |folder: &str| {
            (path.strip_prefix(folder)).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        self.folders.retain(|folder, _| above(folder));
    }

    /// `call` again with the folders read anew, when the phone knows a handle kept no more.
    fn fresh<T>(
        &mut self,
        mut call: impl FnMut(&mut Self) -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        match call(self) {
            Err(Fault::NotFound) if !self.folders.is_empty() => {
                self.folders.clear();
                self.ahead.clear();
                self.whole = None;
                call(self)
            }
            answer => answer,
        }
    }
}

impl Phone for Mtp {
    fn facts(&self) -> Facts {
        let info = self.device.device_info();
        Facts {
            maker: info.manufacturer.clone(),
            model: info.model.clone(),
            version: info.device_version.clone(),
            serial: info.serial_number.clone(),
        }
    }

    fn list(&mut self, path: &str, stop: &Stop) -> Result<Vec<Item>, Fault> {
        let path = names::folder(path);
        if path == "/" {
            match self.read_storages() {
                Err(Fault::Busy) if !self.storages.is_empty() => {}
                read => read?,
            }
            return Ok(self.storage_items());
        }
        // Read anew, a file may have changed under its old handle too.
        self.ahead.clear();
        self.whole = None;
        match self.fresh(|this| this.read_folder(path, stop)) {
            // While a file goes there, as it was and with what has come since.
            Err(Fault::Busy) if self.folders.contains_key(path) => {}
            read => read?,
        }
        let entries = self.folders.get(path).into_iter().flatten();
        Ok(entries.map(|known| known.item.clone()).collect())
    }

    fn stat(&mut self, path: &str, stop: &Stop) -> Result<Item, Fault> {
        let path = names::folder(path);
        if names::entry(path).0 == "/" {
            let at = self.storage_of(path)?;
            return Ok(self.storage_items().swap_remove(at));
        }
        Ok(self.known(path, stop)?.item)
    }

    fn read(
        &mut self,
        path: &str,
        offset: u64,
        length: usize,
        stop: &Stop,
    ) -> Result<Vec<u8>, Fault> {
        let path = names::folder(path);
        self.fresh(|this| this.read_known(path, offset, length, stop))
    }

    fn make(
        &mut self,
        path: &str,
        size: u64,
        modified: Option<SystemTime>,
        stop: &Stop,
    ) -> Result<(), Fault> {
        self.begin_file(inside(path)?, size, modified, stop)
    }

    fn append(&mut self, path: &str, data: Vec<u8>) -> Result<(), Fault> {
        self.send_more(path, data)
    }

    fn finish(&mut self, path: &str) -> Result<(), Fault> {
        self.end_file(path)
    }

    fn abort(&mut self, path: &str) {
        self.drop_going(path);
    }

    fn make_folder(&mut self, path: &str, stop: &Stop) -> Result<(), Fault> {
        self.add_folder(inside(path)?, stop)
    }

    fn rename(&mut self, from: &str, to: &str, replace: bool, stop: &Stop) -> Result<(), Fault> {
        self.change_path((inside(from)?, inside(to)?), replace, stop)
    }

    fn remove(&mut self, path: &str, folder: bool, stop: &Stop) -> Result<(), Fault> {
        self.delete_entry(inside(path)?, folder, stop)
    }
}

/// A path inside a storage: the storages themselves are the phone's own.
fn inside(path: &str) -> Result<&str, Fault> {
    let path = names::folder(path);
    match names::entry(path).0 {
        "/" => Err(Fault::Unsupported),
        _ => Ok(path),
    }
}

#[cfg(test)]
#[path = "mtp_tests.rs"]
mod tests;
