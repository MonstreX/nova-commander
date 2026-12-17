//! The changes the user's rights refuse, done as administrator once agreed: written to a `.reg` file of the
//! plugin's own and handed to the system's `reg.exe`, then looked for in the registry.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use nc_plugin_sdk::system::temp_file;
use nc_plugin_sdk::{Error, ErrorKind, msg};

use crate::names::Place;
use crate::regfile::{self, Section};
use crate::work::{Work, cancelled, told};

/// Others may read the file, not change it or put another in its place (`FILE_SHARE_READ`).
const SHARE_READ: u32 = 1;

impl Work<'_> {
    pub(crate) fn ask_admin(self, name: &str) -> Result<(), Error> {
        let lines = [
            msg!(
                NeedsAdmin,
                "Administrator rights are needed to change the key"
            )
            .to_string(),
            name.to_string(),
        ];
        let buttons = [
            msg!(AsAdmin, "Change as &administrator").text(),
            msg!(Cancel, "Cancel").text(),
        ];
        match self.user.ask(&lines, &buttons) {
            Some(0) => Ok(()),
            _ => Err(cancelled()),
        }
    }

    pub(crate) fn change_as_admin(self, sections: &[Section]) -> Result<(), Error> {
        // What `reg.exe` would delete through a link is elsewhere.
        for section in sections.iter().filter(|section| section.delete) {
            self.refuse_links(&section.place)?;
        }
        let bytes = reg_bytes(&self.really(sections)?)?;
        let file = Handed::new(&bytes).map_err(|error| told(&error, ".reg"))?;
        // The places are the real ones already: no view is to be put on them again.
        let arguments = format!("import \"{}\" /reg:64", file.path.display());
        match self.user.as_admin(&arguments) {
            Ok(0) => {}
            Ok(code) => return Err(not_changed(&code.to_string())),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(cancelled()),
            Err(error) => return Err(not_changed(&error.to_string())),
        }
        match self.undone(sections) {
            Some(place) => {
                let text = msg!(NotSeen, "it is not as asked afterwards: {0}");
                Err(not_changed(&text.fill(&[&place.text()])))
            }
            None => Ok(()),
        }
    }

    /// The changes by the places the keys really have: the administrator may be another user, whose
    /// `HKEY_CURRENT_USER` is another one.
    fn really(self, sections: &[Section]) -> Result<Vec<Section>, Error> {
        let really = |section: &Section| {
            let place = self.store.real(&section.place);
            let place = place.map_err(|error| told(&error, &section.place.text()))?;
            Ok(Section {
                place,
                ..section.clone()
            })
        };
        sections.iter().map(really).collect()
    }

    /// The first place the registry shows not to be as the changes leave it. What the user's rights do
    /// not read is taken for done.
    fn undone(self, sections: &[Section]) -> Option<Place> {
        let mut touched = HashSet::new();
        let mut alive = HashSet::new();
        let mut deleted = HashSet::new();
        // From the last change back: only what no later one touched is as it says.
        for section in sections.iter().rev() {
            let lower = |place: Place| place.text().to_lowercase();
            let places: Vec<String> = section.place.up().map(lower).collect();
            if places.iter().any(|place| deleted.contains(place)) {
                continue;
            }
            let own = places[0].clone();
            let wrong = match section.delete {
                true => {
                    let gone = !alive.contains(&own);
                    deleted.insert(own);
                    gone && self.store.can_open(&section.place)
                }
                false => {
                    alive.extend(places);
                    touched.insert(own) && self.store.contradicts(section)
                }
            };
            if wrong {
                return Some(section.place.clone());
            }
        }
        None
    }
}

/// The changes as a `.reg` file's bytes.
pub fn reg_bytes(sections: &[Section]) -> Result<Vec<u8>, Error> {
    regfile::write(sections).map_err(|name| {
        let text = msg!(
            OddName,
            "The name holds a line end, no .reg file can hold it: {0}"
        );
        Error::new(ErrorKind::Other, text.fill(&[&name]))
    })
}

fn not_changed(why: &str) -> Error {
    let text = msg!(
        NotChanged,
        "The registry was not changed as administrator: {0}"
    );
    Error::new(ErrorKind::Other, text.fill(&[&why]))
}

/// The file handed to the administrator's `reg.exe`: held open so that nothing of the user's other
/// programs changes it meanwhile, gone after.
struct Handed {
    path: PathBuf,
    held: Option<File>,
}

impl Handed {
    fn new(bytes: &[u8]) -> io::Result<Self> {
        let (path, mut file) = temp_file("nc-registry", ".reg")?;
        let mut handed = Self { path, held: None };
        file.write_all(bytes)?;
        drop(file);
        handed.held = Some(held_as(&handed.path, bytes)?);
        Ok(handed)
    }
}

/// The file open against changes, its bytes those it was written with.
fn held_as(path: &Path, bytes: &[u8]) -> io::Result<File> {
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ)
        .open(path)?;
    let mut read = Vec::with_capacity(bytes.len());
    file.read_to_end(&mut read)?;
    match read == bytes {
        true => Ok(file),
        false => Err(io::ErrorKind::PermissionDenied.into()),
    }
}

impl Drop for Handed {
    fn drop(&mut self) {
        self.held = None;
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
#[path = "admin_tests.rs"]
mod tests;
