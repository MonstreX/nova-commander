//! The phone's `sync:` service: folders listed, entries described, files read and written. The first form of
//! its requests knows sizes up to 4 GB and leaves out what it may not describe; phones since Android 11 have
//! the second one.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::server::Link;
use super::shell;
use crate::phone::{Fault, Stop};

/// The most data in one piece of a file.
const PIECE: usize = 64 << 10;
const KIND: u32 = 0o170_000;
const FOLDER: u32 = 0o040_000;
const LINK: u32 = 0o120_000;
const FILE: u32 = 0o100_000;
/// The mode of a new file; the phone's storage sets its own.
const NEW_FILE: u32 = FILE | 0o644;
/// No names are longer; a length above is no answer of `sync:`.
const LONGEST: usize = 64 << 10;

/// Which requests the phone has in their second form.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Wide {
    pub list: bool,
    pub stat: bool,
}

/// What the phone tells of an entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stat {
    /// 0: there, but it may not be described.
    mode: u32,
    pub size: u64,
    seconds: i64,
}

impl Stat {
    pub fn is_folder(&self) -> bool {
        self.mode & KIND == FOLDER
    }

    pub fn is_link(&self) -> bool {
        self.mode & KIND == LINK
    }

    /// Not described at all.
    pub fn is_unknown(&self) -> bool {
        self.mode == 0
    }

    pub fn modified(&self) -> Option<SystemTime> {
        let seconds = u64::try_from(self.seconds)
            .ok()
            .filter(|_| self.mode != 0)?;
        UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
    }
}

fn word(data: &[u8], at: usize) -> u32 {
    let bytes = data.get(at..at + 4).and_then(|bytes| bytes.try_into().ok());
    bytes.map_or(0, u32::from_le_bytes)
}

fn long(data: &[u8], at: usize) -> u64 {
    u64::from(word(data, at)) | u64::from(word(data, at + 4)) << 32
}

/// The first form: mode, size, date.
fn short_stat(data: &[u8]) -> Stat {
    Stat {
        mode: word(data, 0),
        size: word(data, 4).into(),
        seconds: word(data, 8).into(),
    }
}

/// The second form: error, device, number, mode, links, owner, group, size, the three dates.
fn wide_stat(data: &[u8]) -> (u32, Stat) {
    let stat = Stat {
        mode: word(data, 20),
        size: long(data, 36),
        seconds: long(data, 52).cast_signed(),
    };
    match word(data, 0) {
        0 => (0, stat),
        error => (error, Stat::default()),
    }
}

/// `ENOENT`, `ENOTDIR`: nothing is there.
fn is_nothing(error: u32) -> bool {
    matches!(error, 2 | 20)
}

/// A conversation with the service.
pub struct Sync {
    link: Link,
    wide: Wide,
}

impl Sync {
    pub fn new(link: Link, wide: Wide) -> Self {
        Self { link, wide }
    }

    fn ask(&mut self, id: &[u8; 4], path: &str) -> Result<(), Fault> {
        let mut request = id.to_vec();
        let length = u32::try_from(path.len()).map_err(|_| Fault::NotFound)?;
        request.extend(length.to_le_bytes());
        request.extend(path.as_bytes());
        self.link.send(&request)
    }

    fn id(&mut self) -> Result<[u8; 4], Fault> {
        let mut id = [0; 4];
        self.link.fill(&mut id)?;
        Ok(id)
    }

    /// The text of a `FAIL`, as a fault.
    fn failed(&mut self) -> Result<Fault, Fault> {
        let mut length = [0; 4];
        self.link.fill(&mut length)?;
        let length = u32::from_le_bytes(length) as usize;
        let mut text = vec![0; length.min(LONGEST)];
        self.link.fill(&mut text)?;
        Ok(shell::fault_of(&String::from_utf8_lossy(&text)))
    }

    /// The entries of the folder `path`, links as links; a folder that may not be read has none.
    pub fn list(&mut self, path: &str, stop: &Stop) -> Result<Vec<(String, Stat)>, Fault> {
        let wide = self.wide.list;
        self.ask(if wide { b"LIS2" } else { b"LIST" }, path)?;
        let mut entries = Vec::new();
        let mut data = vec![0; if wide { 72 } else { 16 }];
        loop {
            let id = self.id()?;
            match &id {
                b"DENT" | b"DNT2" | b"DONE" => self.link.fill(&mut data)?,
                b"FAIL" => return Err(self.failed()?),
                _ => return Err(Fault::Gone),
            }
            if &id == b"DONE" {
                return Ok(entries);
            }
            let length = word(&data, data.len() - 4) as usize;
            if length > LONGEST {
                return Err(Fault::Gone);
            }
            let mut name = vec![0; length];
            self.link.fill(&mut name)?;
            let name = String::from_utf8_lossy(&name).into_owned();
            let stat = if wide {
                wide_stat(&data).1
            } else {
                short_stat(&data)
            };
            if !matches!(name.as_str(), "." | ".." | "") {
                entries.push((name, stat));
            }
            // The rest of the answer is left unread: the caller gives this conversation up.
            stop.check()?;
        }
    }

    /// The entry `path`, a link as itself.
    pub fn stat(&mut self, path: &str) -> Result<Stat, Fault> {
        if !self.wide.stat {
            self.ask(b"STAT", path)?;
            let mut data = [0; 12];
            return match &self.id()? {
                b"STAT" => {
                    self.link.fill(&mut data)?;
                    let stat = short_stat(&data);
                    // It tells no reasons: nothing is there, or it may not be described.
                    if stat.is_unknown() {
                        Err(Fault::NotFound)
                    } else {
                        Ok(stat)
                    }
                }
                _ => Err(Fault::Gone),
            };
        }
        self.ask(b"LST2", path)?;
        let mut data = [0; 68];
        match &self.id()? {
            b"LST2" => self.link.fill(&mut data)?,
            _ => return Err(Fault::Gone),
        }
        match wide_stat(&data) {
            (error, _) if is_nothing(error) => Err(Fault::NotFound),
            (_, stat) => Ok(stat),
        }
    }

    /// What the link `path` leads to: a folder, or the file with its size; `None` for one that leads
    /// nowhere.
    pub fn behind(&mut self, path: &str) -> Result<Option<Stat>, Fault> {
        // A path through the link is never the link itself, in either form.
        match self.stat(&format!("{path}/.")) {
            Ok(stat) if stat.is_folder() => return Ok(Some(stat)),
            Ok(_) | Err(Fault::NotFound) => {}
            Err(fault) => return Err(fault),
        }
        if !self.wide.stat {
            return Ok(None);
        }
        self.ask(b"STA2", path)?;
        let mut data = [0; 68];
        match &self.id()? {
            b"STA2" => self.link.fill(&mut data)?,
            _ => return Err(Fault::Gone),
        }
        Ok(Some(wide_stat(&data).1).filter(|stat| !stat.is_unknown()))
    }

    /// The file `path` from its beginning.
    pub fn receive(mut self, path: &str) -> Result<Receiving, Fault> {
        self.ask(b"RECV", path)?;
        Ok(Receiving {
            sync: self,
            left: 0,
            ended: false,
        })
    }

    /// The new file `path`.
    pub fn send(mut self, path: &str) -> Result<Sending, Fault> {
        self.ask(b"SEND", &format!("{path},{NEW_FILE}"))?;
        Ok(Sending { sync: self })
    }
}

/// A file on its way from the phone.
pub struct Receiving {
    sync: Sync,
    /// Of the piece begun.
    left: usize,
    ended: bool,
}

impl Receiving {
    /// What has come, none at the file's end.
    pub fn some(&mut self, buffer: &mut [u8]) -> Result<usize, Fault> {
        while self.left == 0 && !self.ended {
            match &self.sync.id()? {
                b"DATA" => {
                    let mut length = [0; 4];
                    self.sync.link.fill(&mut length)?;
                    self.left = u32::from_le_bytes(length) as usize;
                }
                b"DONE" => self.ended = true,
                b"FAIL" => return Err(self.sync.failed()?),
                _ => return Err(Fault::Gone),
            }
        }
        if self.ended {
            return Ok(0);
        }
        let most = buffer.len().min(self.left);
        self.sync.link.fill(&mut buffer[..most])?;
        self.left -= most;
        Ok(most)
    }
}

/// A file on its way to the phone.
pub struct Sending {
    sync: Sync,
}

impl Sending {
    pub fn more(&mut self, data: &[u8]) -> Result<(), Fault> {
        for piece in data.chunks(PIECE) {
            let length = u32::try_from(piece.len()).unwrap_or_default();
            let mut head = b"DATA".to_vec();
            head.extend(length.to_le_bytes());
            let sent = self.sync.link.send(&head);
            if let Err(fault) = sent.and_then(|()| self.sync.link.send(piece)) {
                // The phone may have said why before it let the connection go.
                return Err(match self.sync.id() {
                    Ok(id) if &id == b"FAIL" => self.sync.failed().unwrap_or(fault),
                    _ => fault,
                });
            }
        }
        Ok(())
    }

    /// The file is whole and gets its date.
    pub fn end(mut self, modified: SystemTime) -> Result<(), Fault> {
        let since = modified.duration_since(UNIX_EPOCH).unwrap_or_default();
        let seconds = u32::try_from(since.as_secs()).unwrap_or(u32::MAX);
        let mut request = b"DONE".to_vec();
        request.extend(seconds.to_le_bytes());
        self.sync.link.send(&request)?;
        match &self.sync.id()? {
            b"OKAY" => Ok(()),
            b"FAIL" => Err(self.sync.failed()?),
            _ => Err(Fault::Gone),
        }
    }
}
