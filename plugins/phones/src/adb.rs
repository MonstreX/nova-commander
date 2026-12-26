//! A phone with USB debugging on, reached through the user's own `adb` (ADR-0043 §8; far2l's ADB plugin the
//! measure): its storages and, beyond what MTP shows, its whole file system as far as the shell's user may
//! look. Each request has a connection of its own, so a phone reads and writes at the same time.

mod server;
mod shell;
mod sync;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

use nc_plugin_sdk::msg;

use crate::names;
use crate::phone::{Facts, Fault, Item, Phone, Stop, free_of};
use crate::phones::Found;

use server::{Known, Link, Server};
use shell::{quoted, run};
use sync::{Receiving, Sending, Stat, Sync, Wide};

/// How many files are read at once: two copies and a viewer.
const MOST_READ: usize = 3;

/// The phones the `adb` server knows; none without `adb`.
pub fn connected() -> Vec<Found> {
    let server = Server::here();
    match server.wake() {
        true => found(server),
        false => Vec::new(),
    }
}

fn found(server: Server) -> Vec<Found> {
    let known = server.phones().unwrap_or_default();
    known
        .into_iter()
        .map(|known| phone(server, known))
        .collect()
}

fn phone(server: Server, known: Known) -> Found {
    let name = match known.model.is_empty() {
        true => &known.serial,
        false => &known.model,
    };
    let note = match known.state.as_str() {
        "device" => "ADB".to_string(),
        "unauthorized" => msg!(AllowIt, "ADB: allow it on its screen").to_string(),
        state => format!("ADB: {state}"),
    };
    Found {
        key: format!("adb:{}", known.serial),
        name: format!("{name} (ADB)"),
        serial: known.serial.clone(),
        note,
        open: Arc::new(move || Ok(Box::new(Adb::open(server, &known)?) as Box<dyn Phone>)),
    }
}

/// A storage as the panel shows it and the phone's folder it is.
struct Place {
    item: Item,
    /// With no slash at its end: the file system's is empty.
    folder: String,
}

enum Source {
    /// From the file's beginning.
    Whole(Receiving),
    /// From the middle: the shell's `tail`.
    Tail(Link),
}

/// A file being read, from where it was read last.
struct Reading {
    path: String,
    at: u64,
    source: Source,
}

/// A file being written.
struct Going {
    sending: Sending,
    size: u64,
    sent: u64,
    modified: Option<SystemTime>,
}

struct Adb {
    server: Server,
    serial: String,
    wide: Wide,
    facts: Facts,
    places: Vec<Place>,
    /// The conversation about folders and entries, kept between the questions.
    sync: Option<Sync>,
    reading: Vec<Reading>,
    going: HashMap<String, Going>,
}

impl Adb {
    fn open(server: Server, known: &Known) -> Result<Self, Fault> {
        // As it is now: allowed since it was listed, or locked out.
        let now = server.phones()?.into_iter();
        let now = now
            .filter(|one| one.serial == known.serial)
            .map(|one| one.state)
            .next();
        match now.as_deref() {
            Some("device") => {}
            Some("unauthorized") => return Err(Fault::Untrusted),
            Some("no permissions") => return Err(Fault::NoRights),
            Some(state) => return Err(Fault::Other(state.to_string())),
            None => return Err(Fault::Gone),
        }
        let serial = known.serial.clone();
        let features = server.features(&serial)?;
        let has = |name: &str| features.iter().any(|feature| feature == name);
        let wide = Wide {
            list: has("ls_v2"),
            stat: has("stat_v2"),
        };
        let asked = "getprop ro.product.manufacturer; getprop ro.product.model; \
            getprop ro.build.version.release";
        let said = run(server, &serial, asked)?;
        let mut lines = said.lines().map(|line| line.trim().to_string());
        let mut next = || lines.next().unwrap_or_default();
        let facts = Facts {
            maker: next(),
            model: next(),
            version: next(),
            serial: serial.clone(),
        };
        Ok(Self {
            server,
            serial,
            wide,
            facts,
            places: Vec::new(),
            sync: None,
            reading: Vec::new(),
            going: HashMap::new(),
        })
    }

    fn run(&self, command: &str) -> Result<String, Fault> {
        run(self.server, &self.serial, command)
    }

    fn new_sync(&self) -> Result<Sync, Fault> {
        let link = self.server.service(&self.serial, "sync:")?;
        Ok(Sync::new(link, self.wide))
    }

    /// `call` in the conversation kept; one that failed is given up, as its answer may be half read. A
    /// conversation the phone has ended since is begun anew once.
    fn ask<T>(&mut self, mut call: impl FnMut(&mut Sync) -> Result<T, Fault>) -> Result<T, Fault> {
        let kept = self.sync.take();
        let old = kept.is_some();
        let mut sync = kept.map_or_else(|| self.new_sync(), Ok)?;
        let mut answer = call(&mut sync);
        if old && matches!(answer, Err(Fault::Gone)) {
            sync = self.new_sync()?;
            answer = call(&mut sync);
        }
        if matches!(answer, Ok(_) | Err(Fault::NotFound)) {
            self.sync = Some(sync);
        }
        answer
    }

    fn read_places(&mut self) -> Result<(), Fault> {
        let volumes = shell::volumes(&self.run(shell::VOLUMES)?);
        let mut places: Vec<Place> = (volumes.into_iter())
            .map(|volume| {
                let name = match volume.folder.strip_prefix("/storage/") {
                    Some(card) => msg!(Card, "Card {0}").fill(&[&card]),
                    None => msg!(Internal, "Internal storage").to_string(),
                };
                let room = volume.room.map(|(free, whole)| free_of(free, whole));
                Place {
                    item: Item {
                        note: room.unwrap_or_default(),
                        free: volume.room.map(|(free, _)| free),
                        ..Item::folder(&name)
                    },
                    folder: volume.folder,
                }
            })
            .collect();
        places.push(Place {
            item: Item::folder(msg!(FileSystem, "File system").text()),
            folder: String::new(),
        });
        self.places = places;
        Ok(())
    }

    /// The folder of the storage `path` is in and the phone's own path of it (the storage's own ends in a
    /// slash).
    fn own(&mut self, path: &str) -> Result<(String, String), Fault> {
        let (storage, inside) = names::first(path).ok_or(Fault::Unsupported)?;
        let find = |this: &Self| {
            let place = this
                .places
                .iter()
                .find(|place| place.item.name == storage)?;
            Some(place.folder.clone())
        };
        let folder = match find(self) {
            Some(folder) => folder,
            None => {
                self.read_places()?;
                find(self).ok_or(Fault::NotFound)?
            }
        };
        Ok((folder.clone(), format!("{folder}{}", names::folder(inside))))
    }

    /// The phone's own path of an entry: the storages themselves are not to be changed.
    fn own_entry(&mut self, path: &str) -> Result<(String, String), Fault> {
        match self.own(path)? {
            (_, own) if own.ends_with('/') => Err(Fault::Unsupported),
            own => Ok(own),
        }
    }

    /// The entry `path` with what a link leads to.
    fn item(sync: &mut Sync, path: &str, name: String, stat: Stat) -> Result<Item, Fault> {
        let behind = match stat.is_link() {
            true => sync.behind(path)?,
            false => None,
        };
        let shown = behind.unwrap_or(stat);
        Ok(Item {
            name,
            folder: shown.is_folder(),
            link: stat.is_link(),
            size: if shown.is_folder() { 0 } else { shown.size },
            modified: shown.modified(),
            note: match stat.is_unknown() {
                true => msg!(NoDetails, "the phone tells nothing of it").to_string(),
                false => String::new(),
            },
            ..Item::default()
        })
    }

    /// Nothing read of `own` or under it is gone on with: it is another file now.
    fn forget(&mut self, own: &str) {
        let under = |path: &str| {
            (path.strip_prefix(own)).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        self.reading.retain(|one| !under(&one.path));
    }

    /// The file `path` open for reading from `offset`: gone on with when it was read up to there. Read
    /// from its beginning, it may be another file than the one read before.
    fn reading(&mut self, path: &str, offset: u64) -> Result<Reading, Fault> {
        if offset == 0 {
            self.forget(path);
        }
        let kept = |one: &Reading| one.path == path && one.at == offset;
        if let Some(at) = self.reading.iter().position(kept) {
            return Ok(self.reading.remove(at));
        }
        let source = match offset {
            0 => Source::Whole(self.new_sync()?.receive(path)?),
            offset => {
                let command = format!("exec:tail -c +{} {} 2>/dev/null", offset + 1, quoted(path));
                Source::Tail(self.server.service(&self.serial, &command)?)
            }
        };
        Ok(Reading {
            path: path.to_string(),
            at: offset,
            source,
        })
    }

    /// `tail` says nothing of why it ended: at the file's end, or with the cable pulled out.
    fn is_whole(&mut self, path: &str, read: u64) -> Result<(), Fault> {
        let size = self.ask(|sync| {
            let stat = sync.stat(path)?;
            let behind = if stat.is_link() {
                sync.behind(path)?
            } else {
                None
            };
            Ok(behind.unwrap_or(stat).size)
        })?;
        if read < size {
            Err(Fault::Gone)
        } else {
            Ok(())
        }
    }

    /// Whether the two names are of one file: in another case, through a link, or `/sdcard` and its
    /// storage's own folder.
    fn is_same(&self, one: &str, other: &str) -> bool {
        let same = format!("[ {} -ef {} ]", quoted(one), quoted(other));
        self.run(&same).is_ok()
    }

    /// Whether `to` would be on the file system `from` is on: between two `mv` copies it all in one
    /// silent command, and the program's copy shows its way and stops at Esc.
    fn one_mount(&self, from: &str, to: &str) -> Result<bool, Fault> {
        let (from, folder) = (quoted(from), quoted(&names::slashed(names::entry(to).0)));
        // Neither told: not one.
        let same = format!(
            "d=$(stat -c %d {from}) && [ -n \"$d\" ] && [ \"$d\" = \"$(stat -c %d {folder})\" ]"
        );
        match self.run(&same) {
            Ok(_) => Ok(true),
            Err(Fault::Gone) => Err(Fault::Gone),
            Err(_) => Ok(false),
        }
    }

    /// Nothing is at `path` and something may be put there.
    fn vacant(&self, path: &str) -> Result<(), Fault> {
        let folder = names::entry(path).0;
        let (path, folder) = (quoted(path), quoted(&names::slashed(folder)));
        let said = self.run(&format!(
            "if [ -e {path} ] || [ -L {path} ]; then echo there; \
             elif [ ! -d {folder} ]; then echo nowhere; \
             elif [ ! -w {folder} ]; then echo shut; fi"
        ))?;
        match said.trim() {
            "" => Ok(()),
            "there" => Err(Fault::Exists),
            "shut" => Err(Fault::Denied),
            _ => Err(Fault::NotFound),
        }
    }

    /// The file begun is not to be there.
    fn give_up(&mut self, path: &str) -> Result<(), Fault> {
        if self.going.remove(path).is_some() {
            let (_, own) = self.own_entry(path)?;
            self.run(&format!("rm -f {}", quoted(&own)))?;
        }
        Ok(())
    }
}

impl Phone for Adb {
    fn facts(&self) -> Facts {
        self.facts.clone()
    }

    fn list(&mut self, path: &str, stop: &Stop) -> Result<Vec<Item>, Fault> {
        if names::first(path).is_none() {
            self.read_places()?;
            return Ok(self.places.iter().map(|place| place.item.clone()).collect());
        }
        let folder = names::slashed(&self.own(path)?.1);
        let items = self.ask(|sync| {
            let listed = sync.list(&folder, stop)?;
            let items = listed.into_iter().map(|(name, stat)| {
                stop.check()?;
                let path = format!("{folder}{name}");
                Self::item(sync, &path, name, stat)
            });
            items.collect::<Result<Vec<Item>, Fault>>()
        })?;
        if items.is_empty() {
            // The service tells an empty folder and one it may not read alike.
            self.run(&format!("ls {} >/dev/null", quoted(&folder)))?;
        }
        Ok(items)
    }

    fn stat(&mut self, path: &str, _stop: &Stop) -> Result<Item, Fault> {
        let (_, own) = self.own(path)?;
        let name = names::entry(path).1.to_string();
        if own.ends_with('/') {
            return Ok(Item::folder(&name));
        }
        self.ask(|sync| {
            let stat = sync.stat(&own)?;
            Self::item(sync, &own, name.clone(), stat)
        })
    }

    fn read(
        &mut self,
        path: &str,
        offset: u64,
        length: usize,
        stop: &Stop,
    ) -> Result<Vec<u8>, Fault> {
        let (_, own) = self.own_entry(path)?;
        let mut reading = self.reading(&own, offset)?;
        let mut data = vec![0; length];
        let mut filled = 0;
        while filled < length {
            stop.check()?;
            let count = match &mut reading.source {
                Source::Whole(file) => file.some(&mut data[filled..])?,
                Source::Tail(link) => link.some(&mut data[filled..])?,
            };
            if count == 0 {
                // Ended: not kept, the file may be longer the next time.
                data.truncate(filled);
                if matches!(reading.source, Source::Tail(_)) {
                    self.is_whole(&own, offset + filled as u64)?;
                }
                return Ok(data);
            }
            filled += count;
        }
        reading.at += filled as u64;
        if self.reading.len() >= MOST_READ {
            self.reading.remove(0);
        }
        self.reading.push(reading);
        Ok(data)
    }

    fn make(
        &mut self,
        path: &str,
        size: u64,
        modified: Option<SystemTime>,
        _stop: &Stop,
    ) -> Result<(), Fault> {
        let (_, own) = self.own_entry(path)?;
        self.vacant(&own)?;
        self.forget(&own);
        let going = Going {
            sending: self.new_sync()?.send(&own)?,
            size,
            sent: 0,
            modified,
        };
        self.going.insert(names::folder(path).to_string(), going);
        Ok(())
    }

    fn append(&mut self, path: &str, data: Vec<u8>) -> Result<(), Fault> {
        let path = names::folder(path);
        let going = self.going.get_mut(path).ok_or(Fault::Gone)?;
        going.sent += data.len() as u64;
        let sent = match going.sent > going.size {
            true => Err(Fault::Changed),
            false => going.sending.more(&data),
        };
        if sent.is_err() {
            let _ = self.give_up(path);
        }
        sent
    }

    fn finish(&mut self, path: &str) -> Result<(), Fault> {
        let path = names::folder(path);
        let whole = self.going.get(path).map(|going| going.sent == going.size);
        if !whole.ok_or(Fault::Gone)? {
            let _ = self.give_up(path);
            return Err(Fault::Changed);
        }
        let going = self.going.remove(path).ok_or(Fault::Gone)?;
        let modified = going.modified.unwrap_or_else(SystemTime::now);
        // The phone deletes what it could not write whole.
        going.sending.end(modified)
    }

    fn abort(&mut self, path: &str) {
        let _ = self.give_up(names::folder(path));
    }

    fn make_folder(&mut self, path: &str, _stop: &Stop) -> Result<(), Fault> {
        let (_, own) = self.own_entry(path)?;
        self.run(&format!("mkdir {}", quoted(&own))).map(drop)
    }

    fn rename(&mut self, from: &str, to: &str, replace: bool, _stop: &Stop) -> Result<(), Fault> {
        let ((here, from), (there, to)) = (self.own_entry(from)?, self.own_entry(to)?);
        let target = match self.ask(|sync| sync.stat(&to)) {
            Ok(stat) => Some(stat),
            Err(Fault::NotFound) => None,
            Err(fault) => return Err(fault),
        };
        let same = target.is_some() && self.is_same(&from, &to);
        if same && from.to_lowercase() != to.to_lowercase() {
            // Replaced by itself, then deleted as the source: it would be lost.
            return Err(Fault::Itself);
        }
        // Between the storages, or the file system's mounts, the phone would copy it all in one silent
        // command.
        if here != there || (here.is_empty() && !self.one_mount(&from, &to)?) {
            return Err(Fault::Unsupported);
        }
        self.forget(&from);
        self.forget(&to);
        // Only the case is another: the phone's storage tells none apart.
        match target.filter(|_| !same) {
            // `mv` would put the one into the other.
            Some(stat) if !replace || stat.is_folder() => return Err(Fault::Exists),
            Some(stat) if stat.is_link() && self.ask(|sync| sync.behind(&to))?.is_some() => {
                self.run(&format!("rm -f {}", quoted(&to)))?;
            }
            _ => {}
        }
        self.run(&format!("mv -f {} {}", quoted(&from), quoted(&to)))
            .map(drop)
    }

    fn remove(&mut self, path: &str, _folder: bool, _stop: &Stop) -> Result<(), Fault> {
        let (_, own) = self.own_entry(path)?;
        self.forget(&own);
        // As it is, not as it was shown: never what a link leads to.
        let command = match self.ask(|sync| sync.stat(&own))?.is_folder() {
            true => "rmdir",
            false => "rm -f",
        };
        self.run(&format!("{command} {}", quoted(&own))).map(drop)
    }
}

#[cfg(test)]
#[path = "adb_tests.rs"]
mod tests;
