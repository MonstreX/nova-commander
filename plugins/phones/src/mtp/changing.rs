//! What changes on a phone over MTP: files sent, folders made, names changed, entries deleted. The
//! folders kept are changed with them: one of ten thousand photos is not read again for each file.

use std::time::{SystemTime, UNIX_EPOCH};

use mtp_rs::{
    DateTime, FileUpload, NewObjectInfo, ObjectHandle, UploadError, UploadPacing, UtcOffset,
};
use nc_plugin_sdk::system::zone_offset;

use super::{Known, Mtp};
use crate::names;
use crate::phone::{Fault, Item, Stop};
use crate::waiting::wait;

/// A file on its way to the phone.
pub(super) struct Going {
    upload: FileUpload,
    modified: Option<SystemTime>,
}

/// `moment` as a phone's clock shows it, with no zone, as Android writes it and reads it best.
pub(super) fn clock(moment: SystemTime, zone: impl Fn(i64) -> i64) -> Option<DateTime> {
    let seconds = i64::try_from(moment.duration_since(UNIX_EPOCH).ok()?.as_secs()).ok()?;
    let mut date = DateTime::from_unix_seconds(seconds + zone(seconds), UtcOffset::UTC)?;
    date.offset = None;
    Some(date)
}

impl Mtp {
    /// `Busy` while the phone takes a file in one piece: it answers nothing else, and who asks is the
    /// one who sends it.
    pub(super) fn free(&self) -> Result<(), Fault> {
        match (self.going.values()).any(|going| going.upload.holds_session()) {
            true => Err(Fault::Busy),
            false => Ok(()),
        }
    }

    /// What the phone kept of a file that failed, deleted; the fault.
    fn failed(&mut self, path: &str, error: UploadError) -> Fault {
        if let Some(partial) = error.partial {
            self.delete_handle(path, partial);
        }
        error.source.into()
    }

    /// The object in the storage of `path`, left to the phone when it does not let it go.
    fn delete_handle(&mut self, path: &str, handle: ObjectHandle) {
        if let Ok(at) = self.storage_of(path) {
            let _ = wait(self.storages[at].storage.delete(handle));
        }
    }

    /// An entry no more at `path`, nor what was under it.
    fn gone(&mut self, path: &str) {
        let (parent, name) = names::entry(path);
        if let Some(entries) = self.folders.get_mut(parent) {
            entries.retain(|known| known.item.name != name);
        }
        let under = |folder: &str| {
            (folder.strip_prefix(path)).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        self.folders.retain(|folder, _| !under(folder));
    }

    /// An entry at `path` now.
    fn came(&mut self, path: &str, mut known: Known) {
        let (parent, name) = names::entry(path);
        known.item.name = name.to_string();
        if let Some(entries) = self.folders.get_mut(parent) {
            entries.retain(|known| known.item.name != name);
            entries.push(known);
        }
    }

    /// Nothing is at `path` yet.
    fn vacant(&mut self, path: &str, stop: &Stop) -> Result<(), Fault> {
        match self.known(path, stop) {
            Ok(_) => Err(Fault::Exists),
            Err(Fault::NotFound) => Ok(()),
            Err(fault) => Err(fault),
        }
    }

    /// `call` with the handle of the folder `parent`; once more when the phone gave it a new one.
    fn within<T>(
        &mut self,
        parent: &str,
        stop: &Stop,
        mut call: impl FnMut(&mut Self, Option<ObjectHandle>) -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        let handle = self.folder_handle(parent, stop)?;
        match call(self, handle) {
            // What a phone says of a folder it knows no more differs.
            Err(fault @ (Fault::NotFound | Fault::Other(_))) if handle.is_some() => {
                let before = handle;
                self.folders.clear();
                let handle = self.folder_handle(parent, stop)?;
                match handle == before {
                    true => Err(fault),
                    false => call(self, handle),
                }
            }
            answer => answer,
        }
    }

    pub(super) fn begin_file(
        &mut self,
        path: &str,
        size: u64,
        modified: Option<SystemTime>,
        stop: &Stop,
    ) -> Result<(), Fault> {
        // One at a time: on Windows the first bytes of a file take the phone until its last ones, and those
        // of a second one would wait for it on the very thread that is to bring the first one's.
        if !self.going.is_empty() {
            return Err(Fault::Busy);
        }
        self.vacant(path, stop)?;
        let at = self.storage_of(path)?;
        let (parent, name) = names::entry(path);
        let upload = self.within(parent, stop, |this, handle| {
            let mut info = NewObjectInfo::file(name, size);
            if let Some(date) = modified.and_then(|modified| clock(modified, zone_offset)) {
                info = info.with_modified(date);
            }
            let storage = &this.storages[at].storage;
            wait(storage.start_upload(handle, info, UploadPacing::default()))
                .map_err(|error| this.failed(path, error))
        })?;
        (self.going).insert(path.to_string(), Going { upload, modified });
        Ok(())
    }

    pub(super) fn send_more(&mut self, path: &str, data: Vec<u8>) -> Result<(), Fault> {
        let going = self.going.get_mut(path).ok_or(Fault::Gone)?;
        if going.upload.bytes_written() + data.len() as u64 > going.upload.size() {
            self.drop_going(path);
            return Err(Fault::Changed);
        }
        let sent = wait(going.upload.write_chunk(data.into()));
        sent.map_err(|error| {
            self.going.remove(path);
            self.failed(path, error)
        })
    }

    pub(super) fn end_file(&mut self, path: &str) -> Result<(), Fault> {
        let going = self.going.get(path).ok_or(Fault::Gone)?;
        let size = going.upload.size();
        if going.upload.bytes_written() < size {
            self.drop_going(path);
            return Err(Fault::Changed);
        }
        let Some(Going { upload, modified }) = self.going.remove(path) else {
            return Err(Fault::Gone);
        };
        let handle = wait(upload.finish()).map_err(|error| self.failed(path, error))?;
        let item = Item {
            size,
            modified: modified.or_else(|| Some(SystemTime::now())),
            ..Item::default()
        };
        self.came(
            path,
            Known {
                item,
                handle,
                mute: false,
            },
        );
        Ok(())
    }

    /// The file given up: what the phone has of it is deleted.
    pub(super) fn drop_going(&mut self, path: &str) {
        if let Some(going) = self.going.remove(path)
            && let Some(partial) = wait(going.upload.cancel())
        {
            self.delete_handle(path, partial);
        }
    }

    pub(super) fn add_folder(&mut self, path: &str, stop: &Stop) -> Result<(), Fault> {
        self.free()?;
        self.vacant(path, stop)?;
        let at = self.storage_of(path)?;
        let (parent, name) = names::entry(path);
        let handle = self.within(parent, stop, |this, handle| {
            let storage = &this.storages[at].storage;
            Ok(wait(storage.create_folder(handle, name))?)
        })?;
        let item = Item {
            modified: Some(SystemTime::now()),
            ..Item::folder(name)
        };
        self.came(
            path,
            Known {
                item,
                handle,
                mute: false,
            },
        );
        self.folders.insert(path.to_string(), Vec::new());
        Ok(())
    }

    /// One entry deleted; a folder only when it is empty: a phone deletes one with all that is in it.
    pub(super) fn delete_entry(
        &mut self,
        path: &str,
        folder: bool,
        stop: &Stop,
    ) -> Result<(), Fault> {
        self.free()?;
        let at = self.storage_of(path)?;
        if folder {
            self.fresh(|this| this.read_folder(path, stop))?;
            if self
                .folders
                .get(path)
                .is_some_and(|entries| !entries.is_empty())
            {
                return Err(Fault::NotEmpty);
            }
        }
        self.fresh(|this| {
            let known = this.known(path, stop)?.described()?;
            if known.item.folder != folder {
                return Err(Fault::Unsupported);
            }
            Ok(wait(this.storages[at].storage.delete(known.handle))?)
        })?;
        self.gone(path);
        Ok(())
    }

    /// The entry at `path`, asked of the phone again by its handle.
    fn alive(&mut self, path: &str, stop: &Stop) -> Result<Known, Fault> {
        let at = self.storage_of(path)?;
        self.fresh(|this| {
            let known = this.known(path, stop)?.described()?;
            wait(this.storages[at].storage.get_object_info(known.handle))?;
            Ok(known)
        })
    }

    /// `from` to be `to`, another name, another folder of the same storage, or both. With `replace`
    /// a file there before waits under another name until the new one has its place.
    pub(super) fn change_path(
        &mut self,
        (from, to): (&str, &str),
        replace: bool,
        stop: &Stop,
    ) -> Result<(), Fault> {
        self.free()?;
        let can = *self.device.capabilities();
        let moved = names::entry(from).0 != names::entry(to).0;
        if self.storage_of(from)? != self.storage_of(to)? || (moved && !can.can_move) {
            return Err(Fault::Unsupported);
        }
        let known = self.alive(from, stop)?;
        let old = match self.known(to, stop) {
            Ok(there) if there.handle == known.handle => None,
            Ok(there) if replace && !there.item.folder && !there.mute => Some(there),
            Ok(_) => return Err(Fault::Exists),
            Err(Fault::NotFound) => None,
            Err(fault) => return Err(fault),
        };
        let renamed = names::entry(from).1 != names::entry(to).1;
        if (renamed || old.is_some()) && !can.can_rename {
            return Err(Fault::Unsupported);
        }
        let Some(old) = old else {
            return self.carry(&known, from, to, stop);
        };
        // By the name it has there: it may differ in case.
        let parent = names::entry(to).0;
        let place = names::join(parent, &old.item.name);
        let aside = self.free_name(parent);
        self.carry(&old, &place, &aside, stop)?;
        if let Err(fault) = self.carry(&known, from, to, stop) {
            let _ = self.carry(&old, &aside, &place, stop);
            return Err(fault);
        }
        self.delete_entry(&aside, false, stop)
    }

    /// A name no entry of the folder `parent` has.
    fn free_name(&self, parent: &str) -> String {
        let taken = |path: &String| {
            let entries = self.folders.get(parent).into_iter().flatten();
            (entries.map(|known| known.item.name.as_str())).any(|name| names::entry(path).1 == name)
        };
        let names = (1..).map(|number| names::join(parent, &format!(".nc-old-{number}")));
        let mut names = names.skip_while(taken);
        names.next().unwrap_or_default()
    }

    /// The object of `from` renamed and moved to `to`, where nothing is.
    fn carry(&mut self, known: &Known, from: &str, to: &str, stop: &Stop) -> Result<(), Fault> {
        let at = self.storage_of(from)?;
        let ((from_parent, old), (to_parent, new)) = (names::entry(from), names::entry(to));
        let moved = from_parent != to_parent;
        if old != new {
            // On its way to another folder it has the new name in the old one for a moment.
            if moved {
                match self.vacant(&names::join(from_parent, new), stop) {
                    Err(Fault::Exists) => return Err(Fault::Unsupported),
                    vacant => vacant?,
                }
            }
            wait(self.storages[at].storage.rename(known.handle, new))?;
        }
        if moved {
            let parent = self.folder_handle(to_parent, stop);
            let placed = parent.and_then(|parent| {
                let parent = parent.unwrap_or(ObjectHandle::ROOT);
                let storage = &self.storages[at].storage;
                Ok(wait(storage.move_object(known.handle, parent, None))?)
            });
            if let Err(fault) = placed {
                if old != new {
                    let _ = wait(self.storages[at].storage.rename(known.handle, old));
                }
                return Err(fault);
            }
        }
        self.gone(from);
        self.came(to, known.clone());
        Ok(())
    }
}

#[cfg(test)]
#[path = "changing_tests.rs"]
mod tests;
