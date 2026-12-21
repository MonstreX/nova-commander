//! The phones connected and the lines to them: the panel's top lists them, a path below begins with one's
//! name. A line is opened when a phone is asked something first and goes with its cable or once no panel
//! shows the phones.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use nc_plugin_sdk::{Error, msg};

use crate::line::Line;
use crate::names;
use crate::phone::{Facts, Fault, Item, Phone, Stop};

/// How a phone is reached.
pub type Open = Arc<dyn Fn() -> Result<Box<dyn Phone>, Fault> + Send + Sync>;

/// A phone found connected.
#[derive(Clone)]
pub struct Found {
    /// The same for the same phone in the same socket.
    pub key: String,
    pub name: String,
    /// Its serial number; empty: not known.
    pub serial: String,
    /// Beside the name: the way it is reached.
    pub note: String,
    pub open: Open,
}

type Finder = Box<dyn Fn() -> Result<Vec<Found>, Fault>>;
/// A phone another program holds made free; the fault to tell when it is not.
type Freer = Box<dyn Fn(&Found, &dyn Fn() -> bool) -> Result<(), Fault>>;

/// How long a phone let go may still be held, and how often it is tried.
const LETTING_GO: Duration = Duration::from_secs(5);
const AGAIN: Duration = Duration::from_millis(100);

/// What a phone told of itself when it was listed last.
#[derive(Debug, Clone, Default)]
pub struct Told {
    pub facts: Facts,
    pub storages: Vec<Item>,
}

pub struct Phones {
    find: Finder,
    free: Freer,
    found: Vec<Found>,
    lines: HashMap<String, Line>,
    told: HashMap<String, Told>,
    /// The names given, by the phones: one is never another phone's while a panel may show it.
    given: HashMap<String, String>,
}

/// Which phone it is, by the way it is reached: in another socket too, when its serial number is known.
fn identity(found: &Found) -> String {
    let way = found.key.split_once(':').map_or("", |(way, _)| way);
    match found.serial.is_empty() {
        true => found.key.clone(),
        false => format!("{way}:{}", found.serial),
    }
}

impl Phones {
    pub fn new(
        find: impl Fn() -> Result<Vec<Found>, Fault> + 'static,
        free: impl Fn(&Found, &dyn Fn() -> bool) -> Result<(), Fault> + 'static,
    ) -> Self {
        Self {
            find: Box::new(find),
            free: Box::new(free),
            found: Vec::new(),
            lines: HashMap::new(),
            told: HashMap::new(),
            given: HashMap::new(),
        }
    }

    /// The phones connected now, each under a name of its own; the line to one unplugged goes.
    pub fn look(&mut self) -> Result<&[Found], Error> {
        let mut found = (self.find)().map_err(|fault| fault.told(crate::title()))?;
        // In one order, whatever the system lists them in.
        found.sort_by(|one, other| (&one.name, &one.key).cmp(&(&other.name, &other.key)));
        // A phone keeps its name, and one unplugged its own: a move or a panel at `/Pixel` would else go
        // on with another phone of that model.
        let mut taken: HashSet<String> = self.given.values().cloned().collect();
        let mut used = HashSet::new();
        let ids: Vec<String> = found.iter().map(identity).collect();
        for (found, id) in found.iter_mut().zip(&ids) {
            // A serial number two phones share (cheap ones say `0123456789ABCDEF`) tells neither: their
            // places do.
            let shared = ids.iter().filter(|other| *other == id).count() > 1;
            let id = match shared {
                true => found.key.clone(),
                false => id.clone(),
            };
            let name = match self.given.get(&id) {
                Some(name) if !used.contains(name) => name.clone(),
                _ => {
                    let name = names::free(&found.name, &taken, msg!(Phone, "Phone").text());
                    taken.insert(name.clone());
                    self.given.insert(id, name.clone());
                    name
                }
            };
            used.insert(name.clone());
            found.name = name;
        }
        let here = |key: &String| found.iter().any(|found| found.key == *key);
        self.lines.retain(|key, _| here(key));
        self.told.retain(|key, _| here(key));
        self.found = found;
        Ok(&self.found)
    }

    /// The phone called `name`: looked for anew when it was not there.
    fn named(&mut self, name: &str) -> Result<Found, Error> {
        let find = |this: &Self| this.found.iter().find(|found| found.name == name).cloned();
        if let Some(found) = find(self) {
            return Ok(found);
        }
        self.look()?;
        find(self).ok_or_else(|| {
            let text = msg!(NotConnected, "The phone is not connected: {0}").fill(&[&name]);
            Error::new(nc_plugin_sdk::ErrorKind::NotFound, text)
        })
    }

    /// `call` done by the phone `path` begins with, on the path inside it.
    pub fn ask<T: Send + 'static>(
        &mut self,
        path: &str,
        stopped: &dyn Fn() -> bool,
        call: impl FnOnce(&mut dyn Phone, &str, &Stop) -> Result<T, Fault> + Send + 'static,
    ) -> Result<T, Error> {
        self.through(path, stopped, false, call)
    }

    /// `call` done by the phone whenever it comes to it, its answer waited for until `enough`: a file
    /// given up is let go of even by a phone that holds a call for minutes.
    pub fn leave<T: Send + 'static>(
        &mut self,
        path: &str,
        enough: &dyn Fn() -> bool,
        call: impl FnOnce(&mut dyn Phone, &str, &Stop) -> Result<T, Fault> + Send + 'static,
    ) -> Result<T, Error> {
        self.through(path, enough, true, call)
    }

    fn through<T: Send + 'static>(
        &mut self,
        path: &str,
        stopped: &dyn Fn() -> bool,
        left: bool,
        call: impl FnOnce(&mut dyn Phone, &str, &Stop) -> Result<T, Fault> + Send + 'static,
    ) -> Result<T, Error> {
        let (name, inside) =
            names::first(path).ok_or_else(|| Fault::Unsupported.told(crate::title()))?;
        let found = self.named(name)?;
        let within = inside.to_string();
        let call = move |phone: &mut dyn Phone, stop: &Stop| call(phone, &within, stop);
        let answer = self.reach(&found, stopped).and_then(|line| match left {
            true => line.leave(stopped, call),
            false => line.ask(stopped, call),
        });
        answer.map_err(|fault| {
            if matches!(fault, Fault::Held | Fault::HeldBy(_)) {
                // Asked about again the next time.
                self.lines.remove(&found.key);
            }
            if fault.ends_connection() {
                // It may be in another socket now, or be another phone.
                self.found.clear();
            }
            let file = names::entry(inside).1;
            fault.told(if file.is_empty() { name } else { file })
        })
    }

    /// The line to the phone; a new one is tried first: another program may hold the phone.
    fn reach(&mut self, found: &Found, stopped: &dyn Fn() -> bool) -> Result<&Line, Fault> {
        let key = &found.key;
        if !self.lines.contains_key(key) {
            let open = Arc::clone(&found.open);
            let line = Line::new(move || open());
            let line = self.lines.entry(key.clone()).or_insert(line);
            let held = || line.ask(stopped, |_, _| Ok(())) == Err(Fault::Held);
            if held() {
                if let Err(fault) = (self.free)(found, stopped) {
                    // Asked about again the next time.
                    self.lines.remove(key);
                    return Err(fault);
                }
                let since = Instant::now();
                while held() && since.elapsed() < LETTING_GO {
                    std::thread::sleep(AGAIN);
                }
            }
        }
        self.lines.get(key).ok_or(Fault::Gone)
    }

    /// The folder `path` of a phone; its storages are remembered as they are listed.
    pub fn list(&mut self, path: &str, stopped: &dyn Fn() -> bool) -> Result<Vec<Item>, Error> {
        let (facts, items) = self.ask(path, stopped, |phone, path, stop| {
            let items = phone.list(path, stop)?;
            Ok((phone.facts(), items))
        })?;
        if let Some((name, "/")) = names::first(path)
            && let Some(found) = self.found.iter().find(|found| found.name == name)
        {
            let storages = items.clone();
            (self.told).insert(found.key.clone(), Told { facts, storages });
        }
        Ok(items)
    }

    /// What the phone `path` begins with told of itself.
    pub fn told(&self, path: &str) -> Option<(&Found, &Told)> {
        let (name, _) = names::first(path)?;
        let found = self.found.iter().find(|found| found.name == name)?;
        Some((found, self.told.get(&found.key)?))
    }

    /// Whether two paths are of one phone.
    pub fn same_phone(one: &str, other: &str) -> bool {
        let name = |path| names::first(path).map(|(name, _)| name);
        name(one).is_some() && name(one) == name(other)
    }

    /// Whether two paths are of one phone reached in two ways (MTP and ADB): a file may be in both.
    pub fn one_device(&self, one: &str, other: &str) -> bool {
        let serial = |path: &str| {
            let (name, _) = names::first(path)?;
            let found = self.found.iter().find(|found| found.name == name)?;
            Some(found.serial.as_str()).filter(|serial| !serial.is_empty())
        };
        serial(one).is_some() && serial(one) == serial(other)
    }

    /// No panel shows the phones: each is let go once it has done what it is at.
    pub fn let_go(&mut self) {
        self.lines.clear();
        self.told.clear();
        self.found.clear();
        self.given.clear();
    }
}

#[cfg(test)]
#[path = "phones_tests.rs"]
mod tests;
