//! A panel's archive: found by its panel, written anew and put in its place (arclite's `close`,
//! `reopen`), extracted (F5 / F6, Alt+F6), its properties shown (Ctrl+A).

use nc_plugin_sdk::{Error, ErrorKind, GetMode, KeyAnswer, KeyPress, msg};
use std::path::Path;

use crate::opened::Opened;
use crate::{ArchivePlugin, extraction, io_error, properties, update_write};

impl ArchivePlugin {
    pub(crate) fn archive(&self, instance: &str) -> Result<&Opened, Error> {
        (self.panels.get(instance)).ok_or_else(|| {
            Error::new(
                ErrorKind::NotFound,
                msg!(TheArchiveIsNotOpen, "The archive is not open"),
            )
        })
    }

    /// The archive written anew (`temp`) put in its place (arclite's `close`, `MoveFileEx`, `reopen`):
    /// every panel of it closed first, then read again with its password, so that none goes on with the
    /// old file (a later update from it would undo this one); the new file gone when it is not placed.
    pub(crate) fn swap_in(&mut self, archive: &Path, temp: &Path) -> Result<(), Error> {
        // The same file whatever its name's case (a new archive typed in another case).
        let same = |path: &Path| {
            path.to_string_lossy().to_lowercase() == archive.to_string_lossy().to_lowercase()
        };
        let sharing: Vec<(String, Option<String>)> = (self.panels.iter())
            .filter(|(_, other)| same(&other.path))
            .map(|(other, opened)| (other.clone(), opened.password.clone()))
            .collect();
        for (other, _) in &sharing {
            self.panels.remove(other);
        }
        let placed = update_write::replace(temp, archive);
        if placed.is_err() {
            let _ = std::fs::remove_file(temp);
        }
        // Every one read again whatever happens to another; the first failure told after.
        let mut reopening = Ok(());
        for (other, password) in sharing {
            match self.load(archive) {
                Ok(Some(mut reopened)) => {
                    reopened.password = password;
                    self.panels.insert(other, reopened);
                }
                Ok(None) => {}
                Err(error) => reopening = reopening.and(Err(error)),
            }
        }
        placed.map_err(|error| io_error(&error))?;
        reopening
    }

    /// The entries `request` asks for of the folder `path` of the panel `instance` extracted; the archive
    /// deleted after when asked (closed first: its panel gone), or (F6) written anew without them.
    pub(crate) fn extract(
        &mut self,
        instance: &str,
        request: &extraction::Request,
    ) -> Result<(), Error> {
        let host = self.host;
        let opened = (self.panels.get_mut(instance)).ok_or_else(|| {
            Error::new(
                ErrorKind::NotFound,
                msg!(TheArchiveIsNotOpen, "The archive is not open"),
            )
        })?;
        let archive = opened.path.clone();
        match extraction::run(host, opened, request, &mut self.batch)? {
            extraction::After::Nothing => Ok(()),
            extraction::After::DeleteArchive if request.mode.top_level => {
                // Shift+F2's panel is no panel shown: arclite's `Far::close_panel` of it closes none.
                self.panels.remove(instance);
                let _ = std::fs::remove_file(&archive);
                Ok(())
            }
            extraction::After::DeleteArchive => {
                self.panels.remove(instance);
                extraction::delete_archive(host, &archive);
                Ok(())
            }
            extraction::After::Replace(temp) => self.swap_in(&archive, &temp),
        }
    }

    /// arclite's Alt+F6 (`Plugin::extract`): the selected entries, or the one under the cursor, into the
    /// archive's folder by the Extract dialog; the panels read again.
    pub(crate) fn extract_here(
        &mut self,
        instance: &str,
        path: &str,
        press: &KeyPress,
    ) -> Result<KeyAnswer, Error> {
        let names = if press.selected.is_empty() {
            press.current.iter().cloned().collect()
        } else {
            press.selected.clone()
        };
        let archive = self.archive(instance)?.path.clone();
        let request = extraction::Request {
            path,
            names: &names,
            destination: archive.parent().map(Path::to_path_buf).unwrap_or_default(),
            mode: GetMode::default(),
            folder: archive.parent(),
            moving: false,
        };
        match self.extract(instance, &request) {
            Err(error) if error.kind == ErrorKind::Cancelled => {}
            other => other?,
        }
        Ok(KeyAnswer {
            reread: true,
            reread_passive: true,
            ..KeyAnswer::default()
        })
    }

    /// arclite's Ctrl+A (`show_attr`): the properties of the entry under the cursor, of its folder on
    /// "..", the archive's own at its root; none (or "...") leaves the key to the program.
    pub(crate) fn show_properties(
        &self,
        instance: &str,
        path: &str,
        press: &KeyPress,
    ) -> KeyAnswer {
        let Some(opened) = self.panels.get(instance) else {
            return KeyAnswer::pass();
        };
        let at = (path, press.current.as_deref());
        let properties = properties::shown_for(opened, at);
        if properties.is_empty() {
            return KeyAnswer::pass();
        }
        let columns = self.host.screen().map_or(80, |screen| screen.columns);
        let width = if columns >= 80 { columns - 20 } else { 60 };
        let dialog = properties::dialog(&properties, usize::try_from(width).unwrap_or(60));
        let closed = self.host.dialog(&dialog);
        let more = dialog.items.len() - 1;
        if closed.button == Some(more) {
            KeyAnswer::pass()
        } else {
            KeyAnswer::default()
        }
    }
}
