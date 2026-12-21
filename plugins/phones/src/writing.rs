//! Files on their way to a phone (ADR-0043 §4). A phone must be told a file's size when it makes the
//! file: one whose size the copy told goes there as it comes; any other (an editor's copy, a file written
//! as text), one copied from the phone to itself and one that came while the phone takes another wait in
//! a private temporary file and go at their end.

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime};

use nc_plugin_sdk::{Coming, Error, ErrorKind, Times};

use crate::phone::{Fault, Phone, Stop};
use crate::phones::Phones;
use crate::scratch::Scratch;

/// How much of a file that waited goes at once.
const PIECE: usize = 1 << 20;
/// How long a phone is waited for to let a stopped file go.
const PATIENCE: Duration = Duration::from_secs(10);
/// How many files written last have their dates known.
const MOST_DATED: usize = 16;

/// Where a file being written is.
enum Writer {
    /// The phone takes it as it comes.
    Straight,
    Waiting(Scratch),
}

#[derive(Default)]
pub struct Writing {
    coming: HashMap<String, Coming>,
    writers: HashMap<String, (Writer, Option<SystemTime>)>,
    /// The dates the files written last were given.
    dated: Vec<(String, SystemTime)>,
}

fn told(error: &std::io::Error, path: &str) -> Error {
    Fault::Other(error.to_string()).told(crate::names::entry(path).1)
}

/// The phone told that no more of `path` comes. Not left at Esc: it has been pressed already, and the
/// phone is to be left in order; one that holds a call longer is told once it is through with it.
fn give_up(phones: &mut Phones, path: &str) -> Result<(), Error> {
    let since = Instant::now();
    let enough = move || since.elapsed() > PATIENCE;
    phones.leave(path, &enough, |phone, path, _| {
        phone.abort(path);
        Ok(())
    })
}

/// The whole of what waited to the phone, as the file `path`.
fn send(
    phone: &mut dyn Phone,
    path: &str,
    scratch: &mut Scratch,
    modified: Option<SystemTime>,
    stop: &Stop,
) -> Result<(), Fault> {
    phone.make(path, scratch.size(), modified, stop)?;
    let mut sent = 0;
    while sent < scratch.size() {
        let piece = match stop.check() {
            Ok(()) => (scratch.part(sent, PIECE)).map_err(|error| Fault::Other(error.to_string())),
            Err(fault) => Err(fault),
        };
        let piece = match piece {
            Ok(piece) if !piece.is_empty() => piece,
            other => {
                phone.abort(path);
                return Err(other.err().unwrap_or(Fault::Changed));
            }
        };
        sent += piece.len() as u64;
        phone.append(path, piece)?;
    }
    phone.finish(path)
}

impl Writing {
    /// Whether a file is on its way now.
    pub fn is_going(&self) -> bool {
        !self.writers.is_empty()
    }

    /// What is known of the file `path` about to be written.
    pub fn told_of(&mut self, path: &str, coming: &Coming) {
        self.coming.insert(path.to_string(), *coming);
    }

    /// The new file `path` begun, with its first `data`.
    pub fn begin(
        &mut self,
        phones: &mut Phones,
        path: &str,
        data: &[u8],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), Error> {
        let coming = self.coming.remove(path).unwrap_or_default();
        let modified = coming.modified;
        let size = coming.size.filter(|_| !coming.from_panel);
        let straight = phones.ask(path, stopped, move |phone, path, stop| {
            let Some(size) = size else {
                // Refused now what would be at the end.
                return match phone.stat(path, stop) {
                    Ok(_) => Err(Fault::Exists),
                    Err(Fault::NotFound) => Ok(false),
                    Err(fault) => Err(fault),
                };
            };
            match phone.make(path, size, modified, stop) {
                Err(Fault::Busy) => Ok(false),
                made => made.map(|()| true),
            }
        });
        let writer = match straight {
            Ok(true) => Writer::Straight,
            Ok(false) => Writer::Waiting(Scratch::new().map_err(|error| told(&error, path))?),
            Err(error) => {
                // Left at Esc, the phone may have begun the file since: it would wait for it forever.
                if error.kind == ErrorKind::Cancelled {
                    let _ = give_up(phones, path);
                }
                return Err(error);
            }
        };
        self.writers.insert(path.to_string(), (writer, modified));
        match data.is_empty() {
            true => Ok(()),
            false => self.add(phones, path, data, stopped),
        }
    }

    /// `data` more of the file `path`.
    pub fn add(
        &mut self,
        phones: &mut Phones,
        path: &str,
        data: &[u8],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), Error> {
        match self.writers.get_mut(path) {
            // Only a file being written grows: a phone adds nothing to one it has.
            None => Err(Fault::Unsupported.told(crate::names::entry(path).1)),
            Some((Writer::Waiting(scratch), _)) => {
                scratch.add(data).map_err(|error| told(&error, path))
            }
            Some((Writer::Straight, _)) => {
                let data = data.to_vec();
                phones.ask(path, stopped, move |phone, path, _| {
                    phone.append(path, data)
                })
            }
        }
    }

    /// The file `path` is whole.
    pub fn end(
        &mut self,
        phones: &mut Phones,
        path: &str,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), Error> {
        let Some((writer, modified)) = self.writers.remove(path) else {
            return Ok(());
        };
        match writer {
            Writer::Straight => {
                phones.ask(path, stopped, |phone, path, _| phone.finish(path))?;
            }
            Writer::Waiting(mut scratch) => {
                phones.ask(path, stopped, move |phone, path, stop| {
                    send(phone, path, &mut scratch, modified, stop)
                })?;
            }
        }
        if let Some(modified) = modified {
            self.dated.retain(|(known, _)| known != path);
            if self.dated.len() >= MOST_DATED {
                self.dated.remove(0);
            }
            self.dated.push((path.to_string(), modified));
        }
        Ok(())
    }

    /// The file `path` will not be whole: nothing of it stays on the phone.
    pub fn drop_file(&mut self, phones: &mut Phones, path: &str) -> Result<(), Error> {
        self.coming.remove(path);
        match self.writers.remove(path) {
            Some((Writer::Straight, _)) => give_up(phones, path),
            _ => Ok(()),
        }
    }

    /// The file `from` is `to` now, with its date.
    pub fn renamed(&mut self, from: &str, to: &str) {
        self.dated.retain(|(known, _)| known != to);
        for (known, _) in &mut self.dated {
            if known == from {
                *known = to.to_string();
            }
        }
    }

    /// Whether `times` are what the file `path` was given as it was made: a phone takes none later.
    pub fn has_times(&self, path: &str, times: &Times) -> bool {
        let seconds = |moment: SystemTime| {
            (moment.duration_since(SystemTime::UNIX_EPOCH)).map_or(0, |since| since.as_secs())
        };
        let given = self.dated.iter().find(|(known, _)| known == path);
        let modified = times
            .modified
            .is_none_or(|asked| given.is_some_and(|(_, given)| seconds(*given) == seconds(asked)));
        modified && times.created.is_none() && times.accessed.is_none() && times.changed.is_none()
    }
}

#[cfg(test)]
#[path = "writing_tests.rs"]
mod tests;
