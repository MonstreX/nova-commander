//! Between the registry and the disk: values written out as files (for the viewer, the editor, F5), keys
//! as a `.reg` file; files taken in as values, a `.reg` file as the changes it tells; the editor's copy of
//! a value put back.

use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use nc_plugin_sdk::{Error, ErrorKind, msg};

use crate::admin::reg_bytes;
use crate::data::{self, Shape};
use crate::names::{self, Place, Target};
use crate::regfile;
use crate::store::Store;
use crate::work::{Work, cancelled, deletion, listed, told};

/// The biggest file taken in as a value: more the registry is not made for.
const MOST_BYTES: u64 = 16 << 20;
/// How much of a file tells whether it is a `.reg` one.
const START: u64 = 512;

/// A value written out for the editor: where it goes back, as what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    pub store: Store,
    pub place: Place,
    pub name: String,
    pub kind: u32,
    pub shape: Shape,
}

/// Where F5 writes the entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// One `.reg` file.
    Reg(PathBuf),
    /// Each value a file in this folder.
    Values(PathBuf),
}

impl Out {
    /// Where the typed `path` points, given from the folder `base`: for a `.reg` file a folder takes it
    /// under the name `name`.
    pub fn of(path: &str, base: &Path, reg: bool, name: &str) -> Self {
        let full = base.join(path.trim().trim_matches('"'));
        let folder = path.trim_end().ends_with(['\\', '/']) || full.is_dir();
        match (reg, folder) {
            (false, _) => Self::Values(full),
            (true, true) => Self::Reg(full.join(name)),
            (true, false) => Self::Reg(full),
        }
    }
}

fn on_disk(path: &Path) -> impl Fn(std::io::Error) -> Error + use<> {
    let name = path.display().to_string();
    move |error| told(&error, &name)
}

impl Work<'_> {
    /// The entries as a `.reg` file: the keys with all under them, the values in their key; none named:
    /// the key itself whole.
    pub fn reg_file(self, place: &Place, names: &[String]) -> Result<Vec<u8>, Error> {
        reg_bytes(&match names {
            [] => self.key_sections(place, place)?,
            names => self.read(place, &self.targets(place, names)?, place)?,
        })
    }

    /// The entries written into the folder as files: a value's bytes as the user reads them, a key as a
    /// `.reg` file. No question, nothing written over; the files with what each is of.
    pub fn write_files(
        self,
        place: &Place,
        names: &[String],
        folder: &Path,
    ) -> Result<Vec<(PathBuf, Option<Edited>)>, Error> {
        let mut used = HashSet::new();
        let mut written = Vec::new();
        for name in names {
            let (data, edited) = match self.target(place, name)? {
                Target::Key(_) => (self.reg_file(place, std::slice::from_ref(name))?, None),
                Target::Value(real) => {
                    let (data, edited) = self.value_file(place, &real)?;
                    (data, Some(edited))
                }
            };
            let ending = if edited.is_none() { ".reg" } else { "" };
            let path = folder.join(unused(&names::file_name(name), ending, &mut used));
            let failed = on_disk(&path);
            fs::create_dir_all(folder).map_err(&failed)?;
            fs::write(&path, data).map_err(&failed)?;
            written.push((path, edited));
        }
        Ok(written)
    }

    fn value_file(self, place: &Place, name: &str) -> Result<(Vec<u8>, Edited), Error> {
        let value = (self.store.value(place, name))
            .and_then(|value| value.ok_or_else(|| std::io::ErrorKind::NotFound.into()))
            .map_err(|error| told(&error, name))?;
        let edited = Edited {
            store: self.store,
            place: place.clone(),
            name: name.to_string(),
            kind: value.kind,
            shape: data::shape(value.kind, &value.data),
        };
        Ok((data::to_file(value.kind, &value.data), edited))
    }

    /// F5 / F6 to the disk: what is there already asked about; `moving`, the entries deleted after.
    pub fn copy_out(
        self,
        place: &Place,
        names: &[String],
        out: &Out,
        moving: bool,
    ) -> Result<(), Error> {
        let targets = self.targets(place, names)?;
        if moving {
            self.refuse_moving(place, &targets)?;
        }
        // Read once the questions are answered: they may stand long.
        let read = || self.read(place, &targets, place);
        let written = match out {
            Out::Reg(path) => {
                if path.exists() {
                    self.ask_replace(&[path.display().to_string()])?;
                }
                let sections = read()?;
                let data = reg_bytes(&sections)?;
                let failed = on_disk(path);
                if let Some(folder) = path.parent() {
                    fs::create_dir_all(folder).map_err(&failed)?;
                }
                fs::write(path, data).map_err(&failed)?;
                sections
            }
            Out::Values(folder) => {
                let mut used = HashSet::new();
                let taken: Vec<String> = (names.iter())
                    .map(|name| unused(&names::file_name(name), "", &mut used))
                    .filter(|name| folder.join(name).exists())
                    .collect();
                self.ask_replace(&taken)?;
                let sections = read()?;
                self.write_files(place, names, folder)?;
                sections
            }
        };
        if !moving {
            return Ok(());
        }
        let still = || self.unchanged(place, &targets, place, &written);
        still()?;
        self.change_if(&deletion(place, &targets), &still)
    }

    /// The files taken into the key (none: the panel's top, which takes `.reg` files alone): each as a
    /// value named as the file, a `.reg` file as the changes it tells, agreed to first; `moving`, a file
    /// taken goes.
    pub fn take(
        self,
        place: Option<&Place>,
        sources: &[PathBuf],
        moving: bool,
    ) -> Result<(), Error> {
        for path in sources {
            if path.is_dir() {
                let text = msg!(NoFolders, "Only files go into a key: {0}");
                let text = text.fill(&[&path.display()]);
                return Err(Error::new(ErrorKind::Unsupported, text));
            }
            match (starts_as_reg(path)?, place) {
                (true, _) => self.import(path)?,
                (false, Some(place)) => self.take_value(place, path)?,
                (false, None) => {
                    let text = msg!(NoKeyHere, "Open a key first: there are only root keys here");
                    return Err(Error::new(ErrorKind::Unsupported, text));
                }
            }
            if moving {
                fs::remove_file(path).map_err(on_disk(path))?;
            }
        }
        Ok(())
    }

    /// The changes of the `.reg` file done once agreed.
    pub fn import(self, path: &Path) -> Result<(), Error> {
        let bytes = fs::read(path).map_err(on_disk(path))?;
        let sections = regfile::parse(&bytes).map_err(|bad| {
            let text = msg!(BadLine, "{0}, line {1}: {2}");
            let text = text.fill(&[&path.display(), &bad.line, &bad.text]);
            Error::new(ErrorKind::Other, text)
        })?;
        let deleted = sections.iter().filter(|section| section.delete);
        let deleted: Vec<String> = deleted.map(|section| section.place.text()).collect();
        let mut lines = vec![
            msg!(
                ImportAsk,
                "Make the changes of the .reg file in the registry?"
            )
            .to_string(),
            path.display().to_string(),
            msg!(ImportCount, "Keys written: {0}, deleted: {1}")
                .fill(&[&(sections.len() - deleted.len()), &deleted.len()]),
        ];
        lines.extend(listed(&deleted));
        let buttons = [
            msg!(Import, "&Import").text(),
            msg!(Cancel, "Cancel").text(),
        ];
        match self.user.ask(&lines, &buttons) {
            Some(0) => self.change(&sections),
            _ => Err(cancelled()),
        }
    }

    fn take_value(self, place: &Place, path: &Path) -> Result<(), Error> {
        let bytes = small_file(path)?;
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        // The name of a value the panel shows so (the default one's, say), or else a new one's.
        let name = match self.store.target(place, &file) {
            Ok(Some(Target::Value(name))) => name,
            _ if file == names::DEFAULT => String::new(),
            _ => names::real(&file),
        };
        let there = (self.store.value(place, &name)).map_err(|error| told(&error, &name))?;
        let (kind, shape) = match &there {
            Some(value) => (value.kind, data::shape(value.kind, &value.data)),
            None => {
                let kind = data::guess_kind(&bytes);
                (kind, data::shape_of(kind))
            }
        };
        let data = data::from_file(kind, shape, &bytes)
            .map_err(|text| Error::new(ErrorKind::Other, text))?;
        if there.is_some() {
            self.ask_replace(&[file.into_owned()])?;
        }
        self.set(place, &name, (kind, data))
    }

    /// The editor's copy of a value back in its place, its type kept.
    pub fn put_back(self, edited: &Edited, path: &Path) -> Result<(), Error> {
        let data = data::from_file(edited.kind, edited.shape, &small_file(path)?)
            .map_err(|text| Error::new(ErrorKind::Other, text))?;
        let work = Work::new(edited.store, self.user);
        work.set(&edited.place, &edited.name, (edited.kind, data))
    }
}

/// `name` with `ending`, numbered while one of these files has it (names in any case, as the disk's).
fn unused(name: &str, ending: &str, used: &mut HashSet<String>) -> String {
    let mut file = format!("{name}{ending}");
    let mut number = 2;
    while !used.insert(file.to_lowercase()) {
        file = format!("{name} ({number}){ending}");
        number += 1;
    }
    file
}

fn starts_as_reg(path: &Path) -> Result<bool, Error> {
    let failed = on_disk(path);
    let mut start = Vec::new();
    let file = fs::File::open(path).map_err(&failed)?;
    file.take(START).read_to_end(&mut start).map_err(&failed)?;
    Ok(regfile::is_reg(&start))
}

fn small_file(path: &Path) -> Result<Vec<u8>, Error> {
    let size = fs::metadata(path).map_err(on_disk(path))?.len();
    if size > MOST_BYTES {
        let text = msg!(TooBig, "The file is too big for a value: {0}");
        let text = text.fill(&[&path.display()]);
        return Err(Error::new(ErrorKind::Other, text));
    }
    fs::read(path).map_err(on_disk(path))
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
