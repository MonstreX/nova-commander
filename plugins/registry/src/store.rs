//! The registry behind a panel, in one view (the 32-bit or the 64-bit one): a key listed, an entry found
//! by its name on the panel, a value read, keys told as the sections of a `.reg` file and such sections
//! done.

use std::io;

use nc_plugin_sdk::FileEntry;
use nc_plugin_sdk::system::registry::{Key, Root, Value, View, same_name};

use crate::data;
use crate::names::{self, Place, Target};
use crate::regfile::Section;

/// The registry in the view `view`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Store {
    pub view: View,
}

/// Asked at each key with its name: true stops the work.
pub type Stop<'a> = &'a mut dyn FnMut(&str) -> bool;

fn stopped() -> io::Error {
    io::ErrorKind::Interrupted.into()
}

fn is_missing(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
}

/// Changes that failed: whether a part of them is made already.
#[derive(Debug)]
pub struct Failed {
    pub error: io::Error,
    pub changed: bool,
}

impl Failed {
    pub fn kind(&self) -> io::ErrorKind {
        self.error.kind()
    }
}

/// What was asked to be gone and is gone already is done.
fn gone(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if is_missing(&error) => Ok(()),
        result => result,
    }
}

impl Store {
    fn open(self, place: &Place, write: bool) -> io::Result<Key> {
        Key::open(place.root, &place.key, self.view, write)
    }

    /// Whether the key is there (one whose reading is refused is).
    pub fn has_key(self, place: &Place) -> bool {
        self.open(place, false)
            .map_or_else(|error| !is_missing(&error), |_| true)
    }

    /// The panel's top: the roots.
    pub fn roots() -> Vec<FileEntry> {
        Root::ALL
            .iter()
            .map(|root| FileEntry {
                description: root.short().to_string(),
                ..FileEntry::folder(root.name())
            })
            .collect()
    }

    /// The key's subkeys as folders, its values as files.
    pub fn list(self, place: &Place) -> io::Result<Vec<FileEntry>> {
        let key = self.open(place, false)?;
        let keys = key.subkeys()?;
        let values = key.values()?;
        let (key_names, value_names) = names::shown_names(&keys, &values);
        let mut entries = Vec::with_capacity(keys.len() + values.len());
        for (sub, name) in keys.iter().zip(key_names) {
            let mut entry = FileEntry::folder(name);
            entry.modified = sub.written;
            entry.columns = vec![String::new()];
            // Its default value: what the key stands for in most of HKEY_CLASSES_ROOT.
            let default = self
                .open(&place.join(&sub.name), false)
                .and_then(|key| key.value(""));
            if let Ok(Some(value)) = default {
                entry.description = data::describe(value.kind, &value.data);
            }
            entries.push(entry);
        }
        let written = key.written().ok().flatten();
        for (value, name) in values.iter().zip(value_names) {
            let mut entry = value_entry(value, name);
            entry.modified = written;
            entries.push(entry);
        }
        Ok(entries)
    }

    /// The entry the panel shows as `name` in the key; none when it is not there.
    pub fn target(self, place: &Place, name: &str) -> io::Result<Option<Target>> {
        if !names::needs_listing(name) {
            if self.has_key(&place.join(name)) {
                return Ok(Some(Target::Key(name.to_string())));
            }
            let value = self.open(place, false)?.value(name)?;
            return Ok(value.map(|_| Target::Value(name.to_string())));
        }
        let key = self.open(place, false)?;
        Ok(names::find(name, &key.subkeys()?, &key.values()?))
    }

    /// The name the panel shows the value `name` by; its own when the key is not read.
    pub fn value_shown(self, place: &Place, name: &str) -> String {
        let listed = self.open(place, false).and_then(|key| {
            let (keys, values) = (key.subkeys()?, key.values()?);
            let (_, names) = names::shown_names(&keys, &values);
            let at = values.iter().position(|value| value.name == name);
            Ok(at.map(|at| names[at].clone()))
        });
        (listed.ok().flatten()).unwrap_or_else(|| names::shown(name))
    }

    /// Where the key really is, whatever names it: `HKEY_CURRENT_USER`, most of the 32-bit view and the
    /// symbolic links are other ways to keys of other names. Of a key not there (or not to be read) it
    /// is where it would be made.
    pub fn real(self, place: &Place) -> io::Result<Place> {
        let mut missing: Vec<&str> = Vec::new();
        let mut at = place.key.as_str();
        loop {
            let there = Place::new(place.root, at);
            let found = match (at, place.root) {
                ("", Root::CurrentUser) => Key::of_current_user().and_then(|key| key.real()),
                // The rest are named by themselves.
                ("", root) => Ok((root, String::new())),
                _ => self.open(&there, false).and_then(|key| key.real()),
            };
            let (root, key) = match found {
                Ok(found) => found,
                Err(error)
                    if !at.is_empty()
                        && matches!(
                            error.kind(),
                            io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
                        ) =>
                {
                    let (parent, name) = at.rsplit_once('\\').unwrap_or(("", at));
                    missing.push(name);
                    at = parent;
                    continue;
                }
                Err(error) => return Err(error),
            };
            let found = Place { root, key };
            return Ok((missing.iter().rev()).fold(found, |place, name| place.join(name)));
        }
    }

    pub fn can_open(self, place: &Place) -> bool {
        self.open(place, false).is_ok()
    }

    /// Whether the registry shows the section's key or values otherwise than it makes them; what is not
    /// to be read shows nothing.
    pub fn contradicts(self, section: &Section) -> bool {
        match self.open(&section.place, false) {
            Err(error) => is_missing(&error) && !deletes_only(section),
            Ok(key) => section.values.iter().any(|(name, content)| {
                key.value(name)
                    .is_ok_and(|there| there.map(|value| (value.kind, value.data)) != *content)
            }),
        }
    }

    /// The value `name` (its real name) of the key.
    pub fn value(self, place: &Place, name: &str) -> io::Result<Option<Value>> {
        self.open(place, false)?.value(name)
    }

    /// One entry as the panel lists it.
    pub fn stat(self, place: &Place, name: &str) -> io::Result<FileEntry> {
        match self.target(place, name)? {
            Some(Target::Key(_)) => Ok(FileEntry::folder(name)),
            Some(Target::Value(real)) => {
                let value = self.value(place, &real)?;
                let value = value.ok_or(io::ErrorKind::NotFound)?;
                Ok(value_entry(&value, name.to_string()))
            }
            None => Err(io::ErrorKind::NotFound.into()),
        }
    }

    /// Whether the key is a symbolic link to another.
    pub fn is_link(self, place: &Place) -> io::Result<bool> {
        match place.parent() {
            Some((parent, name)) => self.open(&parent, false)?.is_link(name),
            None => Ok(false),
        }
    }

    /// The key with all under it as sections at `target` (its own place for an export). A symbolic link
    /// under it is left out: what it points to is elsewhere.
    pub fn sections(self, place: &Place, target: &Place, stop: Stop) -> io::Result<Vec<Section>> {
        let mut found = Vec::new();
        self.collect(place, target, stop, &mut found)?;
        Ok(found)
    }

    fn collect(
        self,
        place: &Place,
        target: &Place,
        stop: Stop,
        found: &mut Vec<Section>,
    ) -> io::Result<()> {
        if stop(&place.text()) {
            return Err(stopped());
        }
        let key = self.open(place, false)?;
        let mut section = Section::key(target.clone());
        for value in key.values()? {
            section = section.value(&value.name, Some((value.kind, value.data)));
        }
        found.push(section);
        for sub in key.subkeys()? {
            if !key.is_link(&sub.name)? {
                self.collect(&place.join(&sub.name), &target.join(&sub.name), stop, found)?;
            }
        }
        Ok(())
    }

    /// The first entry in the key or under it that keeps it from being deleted, with why: a symbolic
    /// link (what it points to is elsewhere), or a key whose name cannot be told to the system.
    pub fn barrier(self, place: &Place, stop: Stop) -> io::Result<Option<(io::ErrorKind, Place)>> {
        if stop(&place.text()) {
            return Err(stopped());
        }
        if place.key.contains('\0') {
            return Ok(Some((io::ErrorKind::InvalidFilename, place.clone())));
        }
        if self.is_link(place)? {
            return Ok(Some((io::ErrorKind::Unsupported, place.clone())));
        }
        for sub in self.open(place, false)?.subkeys()? {
            if let Some(found) = self.barrier(&place.join(&sub.name), stop)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    /// Whether the keys and values the sections make are there as they say: asked before what they were
    /// copied from goes.
    pub fn holds(self, sections: &[Section]) -> bool {
        sections.iter().all(|section| {
            let Ok(key) = self.open(&section.place, false) else {
                return false;
            };
            section.values.iter().all(|(name, content)| {
                let there = key.value(name).ok().flatten();
                there.map(|value| (value.kind, value.data)) == *content
            })
        })
    }

    /// The changes done in their order; the first that fails ends them.
    pub fn apply(self, sections: &[Section], stop: Stop) -> Result<(), Failed> {
        let mut changes = 0;
        self.apply_counted(sections, stop, &mut changes)
            .map_err(|error| Failed {
                error,
                changed: changes > 0,
            })
    }

    fn apply_counted(self, sections: &[Section], stop: Stop, changes: &mut u64) -> io::Result<()> {
        for section in sections {
            if stop(&section.place.text()) {
                return Err(stopped());
            }
            match section.delete {
                true => self.delete_key(&section.place, stop, changes)?,
                false => self.apply_values(section, changes)?,
            }
        }
        Ok(())
    }

    /// The key deleted whole: what would keep some of it is looked for before anything goes.
    fn delete_key(self, place: &Place, stop: Stop, changes: &mut u64) -> io::Result<()> {
        // A root is never deleted.
        let (parent, name) = place.parent().ok_or(io::ErrorKind::InvalidInput)?;
        match self.barrier(place, stop) {
            Ok(None) => {}
            Ok(Some((kind, _))) => return Err(kind.into()),
            Err(error) => return gone(Err(error)),
        }
        let parent = match self.open(&parent, true) {
            Err(error) => return gone(Err(error)),
            Ok(parent) => parent,
        };
        gone(parent.delete_tree(name, stop, changes))
    }

    fn apply_values(self, section: &Section, changes: &mut u64) -> io::Result<()> {
        let key = match self.open(&section.place, true) {
            // No key is made to delete its values.
            Err(error) if is_missing(&error) && deletes_only(section) => return Ok(()),
            Err(error) if is_missing(&error) => {
                let key = Key::create(section.place.root, &section.place.key, self.view)?;
                *changes += 1;
                key
            }
            key => key?,
        };
        for (name, content) in &section.values {
            match content {
                Some((kind, data)) => key.set(name, *kind, data)?,
                None => gone(key.delete_value(name))?,
            }
            *changes += 1;
        }
        Ok(())
    }

    /// The key renamed in its place (one the registry does itself, its time and rights kept). The
    /// system's call knows no view: `Unsupported` for a key that is elsewhere in this one.
    pub fn rename_key(self, place: &Place, name: &str) -> io::Result<()> {
        let (parent, old) = place.parent().ok_or(io::ErrorKind::InvalidInput)?;
        if !self.is_in_place(place)? {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let key = self.open(&parent, true)?;
        if !same_name(old, name) {
            return key.rename(old, name);
        }
        // The registry takes the name in another case for one there already: by a free name between.
        let free = (1..100).map(|number| format!("{name}.nc-case-{number}"));
        let free = free
            .into_iter()
            .find(|free| !self.has_key(&parent.join(free)));
        let free = free.ok_or(io::ErrorKind::AlreadyExists)?;
        key.rename(old, &free)?;
        key.rename(&free, name).inspect_err(|_| {
            let _ = key.rename(&free, old);
        })
    }

    /// Whether the key is in its parent in the program's own view too: the 32-bit one has some elsewhere.
    fn is_in_place(self, place: &Place) -> io::Result<bool> {
        let Some((parent, name)) = place.parent() else {
            return Ok(true);
        };
        Ok(self.view == View::Native
            || self.is_link(place)?
            || self.real(place)? == self.real(&parent)?.join(name))
    }
}

/// Whether the section only deletes values: of no key there it has nothing to do.
fn deletes_only(section: &Section) -> bool {
    !section.values.is_empty() && section.values.iter().all(|(_, content)| content.is_none())
}

/// A value as a file of the panel, named `name` there.
fn value_entry(value: &Value, name: String) -> FileEntry {
    let size = data::to_file(value.kind, &value.data).len();
    FileEntry {
        description: data::describe(value.kind, &value.data),
        columns: vec![data::type_name(value.kind)],
        ..FileEntry::file(name, u64::try_from(size).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
pub mod tests;
