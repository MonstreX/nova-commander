//! Files read from a phone over MTP. A copy takes fewer bytes than it asked for, or none, for the file's
//! end, and a move then deletes the original: the end is told only where the phone says the file ends now.

use mtp_rs::{ByteRange, ObjectHandle};
use nc_plugin_sdk::msg;

use super::{AHEAD, Known, MOST_AHEAD, Mtp, dated};
use crate::names;
use crate::phone::{Fault, Item, Stop};
use crate::scratch::Scratch;
use crate::waiting::wait;

/// A piece of a file read already.
pub(super) struct Ahead {
    handle: ObjectHandle,
    offset: u64,
    data: Vec<u8>,
}

impl Ahead {
    /// What it has of `handle` from `offset`, at most `length` bytes.
    fn part(&self, handle: ObjectHandle, offset: u64, length: usize) -> Option<&[u8]> {
        let start = offset.checked_sub(self.offset)?;
        let start = usize::try_from(start).ok()?;
        let rest = self.data.get(start..).filter(|rest| !rest.is_empty())?;
        (self.handle == handle).then(|| &rest[..rest.len().min(length)])
    }
}

/// A file of a phone that gives only whole ones, in a private temporary file deleted after it.
pub(super) struct Whole {
    /// The file as it was told of then.
    known: Known,
    pub(super) scratch: Scratch,
}

impl Whole {
    /// Whether it is `known` as the phone tells of it now.
    fn is(&self, known: &Known) -> bool {
        let facts = |known: &Known| (known.handle, known.item.size, known.item.modified);
        facts(&self.known) == facts(known)
    }
}

fn io(error: &std::io::Error) -> Fault {
    Fault::Other(error.to_string())
}

/// The phone gives less of a file than it told of: never taken for the file's end.
fn no_data() -> Fault {
    Fault::Other(msg!(NoData, "the phone gives no data of the file").to_string())
}

impl Mtp {
    /// The file `known` at `path` as the phone tells of it now: it may have grown since its folder was
    /// listed. The folder kept is told of it.
    fn look_again(&mut self, at: usize, path: &str, known: &Known) -> Result<Known, Fault> {
        self.free()?;
        let info = wait(self.storages[at].storage.get_object_info(known.handle))?;
        let now = Known {
            item: Item {
                size: info.size,
                modified: dated(info.modified),
                ..known.item.clone()
            },
            ..known.clone()
        };
        let entries = self.folders.get_mut(names::entry(path).0);
        let kept = (entries.into_iter().flatten()).find(|kept| kept.handle == known.handle);
        if let Some(kept) = kept {
            *kept = now.clone();
        }
        Ok(now)
    }

    /// The piece of the file `known` from `offset`, with more of it read for the next ones.
    fn piece(&mut self, at: usize, known: &Known, offset: u64) -> Result<(), Fault> {
        self.free()?;
        let left = known.item.size.saturating_sub(offset);
        let length = u32::try_from(left.min(AHEAD as u64)).unwrap_or(u32::MAX);
        let storage = &self.storages[at].storage;
        let data = wait(storage.read_range(known.handle, offset, length))?;
        if data.is_empty() {
            return Err(no_data());
        }
        // The same file's piece before gives way, else the oldest.
        if let Some(old) = self.ahead.iter().position(|old| old.handle == known.handle) {
            self.ahead.remove(old);
        } else if self.ahead.len() >= MOST_AHEAD {
            self.ahead.remove(0);
        }
        self.ahead.push(Ahead {
            handle: known.handle,
            offset,
            data,
        });
        Ok(())
    }

    /// A file of no bytes has none: Windows' driver tells so of one whose size it does not know, too.
    fn check_empty(&mut self, at: usize, known: &Known) -> Result<(), Fault> {
        self.free()?;
        let storage = &self.storages[at].storage;
        match wait(storage.read_range(known.handle, 0, 1))?.is_empty() {
            true => Ok(()),
            false => Err(Fault::not_told()),
        }
    }

    /// The whole file downloaded, for a phone that gives no parts.
    fn whole(&mut self, at: usize, known: &Known, stop: &Stop) -> Result<&mut Scratch, Fault> {
        if !self.whole.as_ref().is_some_and(|whole| whole.is(known)) {
            self.free()?;
            self.whole = None;
            let mut scratch = Scratch::new().map_err(|error| io(&error))?;
            let storage = &self.storages[at].storage;
            let mut download = wait(storage.download(known.handle, ByteRange::Full))?;
            while let Some(chunk) = wait(download.next_chunk()) {
                stop.check()?;
                scratch.add(&chunk?).map_err(|error| io(&error))?;
            }
            if scratch.size() < known.item.size {
                return Err(no_data());
            }
            let known = known.clone();
            self.whole = Some(Whole { known, scratch });
        }
        let whole = self.whole.as_mut().ok_or(Fault::NotFound)?;
        Ok(&mut whole.scratch)
    }

    /// `length` bytes of the file `path` from `offset`; fewer only where the file ends.
    pub(super) fn read_known(
        &mut self,
        path: &str,
        offset: u64,
        length: usize,
        stop: &Stop,
    ) -> Result<Vec<u8>, Fault> {
        let mut known = self.known(path, stop)?.described()?;
        if known.item.folder {
            return Err(Fault::Unsupported);
        }
        if length == 0 {
            return Ok(Vec::new());
        }
        let at = self.storage_of(path)?;
        let mut looked = offset == 0;
        if looked {
            // Begun anew: nothing of what was read before holds.
            known = self.look_again(at, path, &known)?;
            self.ahead.retain(|ahead| ahead.handle != known.handle);
        }
        if !self.device.capabilities().supports_partial_download {
            let whole = self.whole(at, &known, stop)?;
            return whole.part(offset, length).map_err(|error| io(&error));
        }
        if known.item.size == 0 && offset == 0 {
            return self.check_empty(at, &known).map(|()| Vec::new());
        }
        let mut data = Vec::new();
        loop {
            let from = offset + data.len() as u64;
            if data.len() >= length || from >= known.item.size {
                return Ok(data);
            }
            stop.check()?;
            let rest = length - data.len();
            let part = (self.ahead.iter()).find_map(|ahead| ahead.part(known.handle, from, rest));
            if let Some(part) = part {
                data.extend_from_slice(part);
                continue;
            }
            if !looked {
                looked = true;
                known = self.look_again(at, path, &known)?;
                continue;
            }
            self.piece(at, &known, from)?;
        }
    }
}

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;
