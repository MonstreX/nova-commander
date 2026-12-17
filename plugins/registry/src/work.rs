//! The changes a panel makes: a value set, entries deleted, a key made, a value renamed (the copies and a
//! key's rename: [`crate::moving`]). What the user's rights refuse is asked about and done as administrator
//! ([`crate::admin`]).

use std::io;

use nc_plugin_sdk::system::registry::same_name;
use nc_plugin_sdk::{Error, ErrorKind, msg};

use crate::names::{self, Place, Target};
use crate::regfile::{Content, Section};
use crate::store::Store;

/// The names a question lists.
const NAMED: usize = 5;

/// Asked before what was copied goes from where it was.
pub(crate) type Still<'b> = &'b dyn Fn() -> Result<(), Error>;

/// The user and the system as the work asks them.
pub trait User {
    /// A question in the warning's colours: the button pressed, none for Esc.
    fn ask(&self, lines: &[String], buttons: &[&str]) -> Option<usize>;
    /// The work is at `item`, the `done`th: whether the user stopped it.
    fn stopped(&self, done: u64, item: &str) -> bool;
    /// The system's `reg.exe` as administrator: its exit code.
    fn as_admin(&self, arguments: &str) -> io::Result<u32>;
}

/// The registry of a panel with its user.
#[derive(Clone, Copy)]
pub struct Work<'a> {
    pub store: Store,
    pub user: &'a dyn User,
}

pub fn cancelled() -> Error {
    Error::new(ErrorKind::Cancelled, String::new())
}

/// A failure on `name` as the user reads it.
pub fn told(error: &io::Error, name: &str) -> Error {
    let (kind, text) = match error.kind() {
        io::ErrorKind::Interrupted => return cancelled(),
        io::ErrorKind::NotFound => (
            ErrorKind::NotFound,
            msg!(NotThere, "{0} is not there").fill(&[&name]),
        ),
        io::ErrorKind::PermissionDenied => (
            ErrorKind::Denied,
            msg!(Denied, "Access is denied: {0}").fill(&[&name]),
        ),
        io::ErrorKind::Unsupported => (
            ErrorKind::Unsupported,
            msg!(
                IsLink,
                "A symbolic link to another key is left as it is: {0}"
            )
            .fill(&[&name]),
        ),
        io::ErrorKind::InvalidFilename => (
            ErrorKind::Unsupported,
            msg!(
                OddEntry,
                "The registry's name cannot be written as text, the entry is left as it is: {0}"
            )
            .fill(&[&names::shown(name)]),
        ),
        _ => (ErrorKind::Other, format!("{name}: {error}")),
    };
    Error::new(kind, text)
}

/// A failure after a part of the changes was made.
fn partly(error: Error, name: &str) -> Error {
    let why = match error.kind {
        ErrorKind::Cancelled => name,
        _ => &error.message,
    };
    let text = msg!(PartDone, "A part of the change is made already: {0}");
    Error::new(ErrorKind::Other, text.fill(&[&why]))
}

/// The first names of a list, the rest counted.
pub(crate) fn listed(names: &[String]) -> Vec<String> {
    let mut lines: Vec<String> = names.iter().take(NAMED).cloned().collect();
    if names.len() > NAMED {
        lines.push(msg!(More, "... and {0} more").fill(&[&(names.len() - NAMED)]));
    }
    lines
}

impl<'a> Work<'a> {
    pub fn new(store: Store, user: &'a dyn User) -> Self {
        Self { store, user }
    }

    /// Asked at each key: the progress told, true to stop.
    pub(crate) fn stop(self) -> impl FnMut(&str) -> bool + 'a {
        let mut done = 0;
        move |item: &str| {
            done += 1;
            self.user.stopped(done, item)
        }
    }

    /// The changes done, as administrator when the user's rights refuse them and the user agrees.
    pub fn change(self, sections: &[Section]) -> Result<(), Error> {
        self.change_if(sections, &|| Ok(()))
    }

    /// The changes done; `still` is asked once the user answered the administrator's question, which may
    /// have stood long: whether they are still to be done.
    pub(crate) fn change_if(self, sections: &[Section], still: Still) -> Result<(), Error> {
        let Err(failed) = self.store.apply(sections, &mut self.stop()) else {
            return Ok(());
        };
        let first = sections.first();
        let name = first.map_or_else(String::new, |section| section.place.text());
        let result = match failed.kind() {
            io::ErrorKind::PermissionDenied => (self.ask_admin(&name))
                .and_then(|()| still())
                .and_then(|()| self.change_as_admin(sections)),
            _ => Err(told(&failed.error, &name)),
        };
        match failed.changed {
            true => result.map_err(|error| partly(error, &name)),
            false => result,
        }
    }

    pub(crate) fn refuse_links(self, place: &Place) -> Result<(), Error> {
        match self.store.barrier(place, &mut self.stop()) {
            Ok(None) => Ok(()),
            Ok(Some((kind, found))) => Err(told(&kind.into(), &found.text())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(told(&error, &place.text())),
        }
    }

    /// The entry the panel shows as `name`.
    pub fn target(self, place: &Place, name: &str) -> Result<Target, Error> {
        let missing = || told(&io::ErrorKind::NotFound.into(), name);
        self.store
            .target(place, name)
            .map_err(|error| told(&error, name))?
            .ok_or_else(missing)
    }

    pub fn targets(self, place: &Place, names: &[String]) -> Result<Vec<Target>, Error> {
        names.iter().map(|name| self.target(place, name)).collect()
    }

    /// The value `name` (its real name) set.
    pub fn set(self, place: &Place, name: &str, content: Content) -> Result<(), Error> {
        self.change(&[Section::key(place.clone()).value(name, Some(content))])
    }

    /// The entries deleted, asked about first unless `silent`.
    pub fn delete(self, place: &Place, names: &[String], silent: bool) -> Result<(), Error> {
        let targets = self.targets(place, names)?;
        if !silent {
            let lines = delete_question(names, &targets);
            let buttons = [
                msg!(Delete, "&Delete").text(),
                msg!(Cancel, "Cancel").text(),
            ];
            if self.user.ask(&lines, &buttons) != Some(0) {
                return Err(cancelled());
            }
        }
        self.change(&deletion(place, &targets))
    }

    /// The key `name` made in the key; one there already is no new one.
    pub fn make_key(self, place: &Place, name: &str) -> Result<(), Error> {
        let parts: Vec<&str> = name.split('\\').collect();
        if !parts.iter().all(|part| names::is_key_name(part)) {
            return Err(bad_key_name(name));
        }
        let key = place.join(name);
        if self.store.has_key(&key) {
            return Err(exists(name));
        }
        self.change(&[Section::key(key)])
    }

    /// The entry shown as `name` renamed to the real name `new`.
    pub fn rename(self, place: &Place, name: &str, new: &str) -> Result<(), Error> {
        match self.target(place, name)? {
            Target::Key(old) => self.rename_key(&place.join(&old), new),
            Target::Value(old) => self.rename_value(place, &old, new),
        }
    }

    fn rename_value(self, place: &Place, old: &str, new: &str) -> Result<(), Error> {
        let read = |name: &str| {
            (self.store.value(place, name)).map_err(|error| told(&error, &place.text()))
        };
        let value = read(old)?.ok_or_else(|| told(&io::ErrorKind::NotFound.into(), old))?;
        // Other cases of the same name are the same value: deleted first, then set.
        let same = same_name(old, new);
        if !same && read(new)?.is_some() {
            return Err(exists(new));
        }
        let section = Section::key(place.clone());
        let content = Some((value.kind, value.data));
        self.change(&[match same {
            true => section.value(old, None).value(new, content),
            false => section.value(new, content).value(old, None),
        }])
    }

    /// What is there already: replaced (a key's values among those it has) or nothing done.
    pub fn ask_replace(self, taken: &[String]) -> Result<(), Error> {
        if taken.is_empty() {
            return Ok(());
        }
        let mut lines = vec![msg!(AlreadyThere, "Already there:").to_string()];
        lines.extend(listed(taken));
        let buttons = [
            msg!(Replace, "&Replace").text(),
            msg!(Cancel, "Cancel").text(),
        ];
        match self.user.ask(&lines, &buttons) {
            Some(0) => Ok(()),
            _ => Err(cancelled()),
        }
    }
}

pub fn exists(name: &str) -> Error {
    let text = msg!(Exists, "There is one named so already: {0}");
    Error::new(ErrorKind::Exists, text.fill(&[&name]))
}

pub(crate) fn bad_key_name(name: &str) -> Error {
    let text = msg!(BadKeyName, "No key can be named so: \"{0}\"");
    Error::new(ErrorKind::Other, text.fill(&[&name]))
}

fn delete_question(names: &[String], targets: &[Target]) -> Vec<String> {
    let keys = targets
        .iter()
        .filter(|target| matches!(target, Target::Key(_)))
        .count();
    match (names, keys) {
        ([name], 1) => vec![
            msg!(DeleteKey, "Delete the key with all its subkeys and values?").to_string(),
            name.clone(),
        ],
        ([name], _) => vec![
            msg!(DeleteValue, "Delete the value?").to_string(),
            name.clone(),
        ],
        (names, keys) => {
            let values = names.len() - keys;
            let mut lines = vec![
                msg!(
                    DeleteMany,
                    "Delete {0} keys (with all in them) and {1} values?"
                )
                .fill(&[&keys, &values]),
            ];
            lines.extend(listed(names));
            lines
        }
    }
}

/// The entries deleted, as sections.
pub(crate) fn deletion(place: &Place, targets: &[Target]) -> Vec<Section> {
    let mut values = Section::key(place.clone());
    let mut sections = Vec::new();
    for target in targets {
        match target {
            Target::Key(name) => sections.push(Section::deleted(place.join(name))),
            Target::Value(name) => values = values.value(name, None),
        }
    }
    if !values.values.is_empty() {
        sections.push(values);
    }
    sections
}

#[cfg(test)]
#[path = "work_tests.rs"]
pub mod tests;
