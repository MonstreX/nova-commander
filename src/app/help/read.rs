//! A help file of the user's (HlfViewer's F1, `hlf:`, a link into another `.hlf` file) read off the
//! screen's thread, under a waiting window with Esc (review R1v B2, ADR-0019): one on a share that stopped
//! answering held the whole program. The file read is kept until the help opens it, then let go (a file
//! saved meanwhile is read again the next time). The program's own help files and the plugins' are
//! read as before: they are beside the program.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{HelpWindow, target};
use crate::app::{App, Overlay};
use crate::help::HelpFile;
use crate::lang::msg;

/// The files read ahead, by path, each with what was read (none: it could not be).
static READ: Mutex<Vec<(PathBuf, Option<HelpFile>)>> = Mutex::new(Vec::new());

/// Whether `place` names a help file itself (FAR's `FHELP_CUSTOMFILE`), not a folder: told by its name,
/// never by the disk.
pub(super) fn is_help_file(place: &Path) -> bool {
    crate::help::link::is_help_file(place)
}

/// What was read ahead for `place`, taken: `Some(None)` when it could not be read.
pub(super) fn take_read(place: &Path) -> Option<Option<HelpFile>> {
    let mut read = READ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let at = read.iter().position(|(path, _)| path == place)?;
    Some(read.remove(at).1)
}

/// Whether opening `place` must read it off the screen's thread first: a help file or a folder
/// outside the program's folder (where the plugins' are too), not read ahead yet.
pub(super) fn to_read(place: &Path, program: &Path) -> bool {
    let read = READ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    !place.starts_with(program) && !read.iter().any(|(path, _)| path == place)
}

fn keep(place: PathBuf, file: Option<HelpFile>) {
    let mut read = READ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    read.retain(|(path, _)| *path != place);
    read.push((place, file));
}

impl HelpWindow {
    /// The help file `link` leads to when it must be read ahead first (another `.hlf` file of the
    /// user's): Enter on it waits for the reading ([`App::read_help_link`]).
    pub(super) fn link_to_read(&self, link: &str, program: &Path) -> bool {
        if !link.starts_with('<') {
            return false;
        }
        let (place, _) = target(link, &self.place.folder, program);
        place != self.place.folder
            && to_read(&place, program)
            && !self.read.iter().any(|(path, _)| *path == place)
    }
}

impl App {
    /// `place` read on a worker under a waiting window ("Reading the help file"; Esc lets it go), kept
    /// for the help to open; then `then` done (a link followed in the help in front).
    pub(in crate::app) fn read_help_file(&mut self, place: PathBuf, then: Option<String>) {
        let lines = vec![
            msg!(HelpReading, "Reading the help file").to_string(),
            place.display().to_string(),
        ];
        let language = crate::lang::chosen().help;
        self.wait_for(lines, move || {
            let file = match is_help_file(&place) {
                true => HelpFile::read(&place),
                false => crate::help::open(&place, &language),
            };
            Box::new(move |app: &mut App| {
                keep(place, file);
                let program = app.program_folder();
                if let (Some(link), Some(Overlay::Help(window))) = (then, &mut app.overlay) {
                    window.jump(&link, &program);
                }
            })
        });
    }

    /// The help in front's link waiting to be read ahead (Enter on it), read now.
    pub(super) fn read_help_link(&mut self) {
        let program = self.program_folder();
        let Some(Overlay::Help(window)) = &mut self.overlay else {
            return;
        };
        let Some(link) = window.read_first.take() else {
            return;
        };
        let (place, _) = target(&link, &window.place.folder, &program);
        self.read_help_file(place, Some(link));
    }
}
