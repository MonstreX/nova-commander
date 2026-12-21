//! A copy with a server's side (ADR-0037): the transfer settings its plugin keeps, applied here as
//! WinSCP applies them - the names (`ChangeFileName`), text mode (`UseAsciiTransfer`) and speed limit as
//! the bytes go, the rights an upload gives (`RemoteFileRights`), the times kept or not, a download's
//! read-only mark and an upload's source's archive mark. A side is the server's when it is not on a
//! disk; a copy without the settings is a disk's copy.

use std::collections::HashSet;
use std::io::{self, Read};

use super::engine::Run;
use super::server_names;
use super::shaping::{self, TextMode};
use crate::platform::files::{self, Attributes, Flag};
use crate::vfs::transfer_settings::{TextMode as Text, TransferSettings};
use crate::vfs::{Entry, FileMask, VfsPath, provider_for};

/// The disk's lines end otherwise than a server's LF: the text mode changes them (Windows).
const DISK_LINES_DIFFER: bool = crate::platform::LINE_BREAK.len() > 1;

impl Run<'_> {
    /// The server's transfer settings, when the copy has a server's side: a target typed onto a disk
    /// in a dialog opened for a server leaves them out (U5 review: a disk's copy changed its names,
    /// dropped read-only marks, and failed its verify through the text mode).
    pub(super) fn server(&self) -> Option<&TransferSettings> {
        let request = self.request;
        let off_disk = request.target.as_local().is_none()
            || (request.sources.iter()).any(|source| source.as_local().is_none());
        request.transfer_settings.as_deref().filter(|_| off_disk)
    }

    /// The name a source's `name` takes in `folder` (coming down onto a disk, or going up), when it is
    /// one name there: `..\\x` or `C:\\x` from a listing would write outside the target, `a:b` into a
    /// file's stream; such a name fails. A disk's name is one as it is; one the settings changed is
    /// asked again (U5 review: `.%2E` going up read back as `..`), and going up it may not gain a `\`
    /// (`..%5Cx` on a Windows server).
    pub(super) fn fitting_name(
        &mut self,
        source: &VfsPath,
        name: &str,
        folder: &VfsPath,
    ) -> Option<String> {
        let (from_disk, to_disk) = (source.as_local().is_some(), folder.as_local().is_some());
        let target = match self.server() {
            Some(settings) if !from_disk && !to_disk => {
                server_names::between_servers(name, settings)
            }
            Some(settings) => server_names::target_name(name, settings, to_disk),
            None => name.to_string(),
        };
        let gained_separator = target.contains('\\') && !name.contains('\\');
        let fits =
            (from_disk && target == name) || (folder.accepts_name(&target) && !gained_separator);
        if !fits {
            self.fail(source, &super::texts::NOT_A_NAME.fill(&[&target]));
        }
        fits.then_some(target)
    }

    /// What `source` is: a server's plain file as its folder's listing just gave it (asked once, as the
    /// panel's own copy did), anything else asked now; a retry asks again.
    pub(super) fn entry_of(&mut self, source: &VfsPath) -> io::Result<Entry> {
        match (self.listed.take()).filter(|(path, _)| path == source) {
            Some((_, entry)) => Ok(entry),
            None => super::sides::stat(source),
        }
    }

    /// The child `entry` of the folder `source` copied into `destination`: its entry kept for it when
    /// it is a server's plain file; written without a look first into a server's folder this copy
    /// `made` (the names it took so far), unless its name is taken there already (two names that the
    /// settings' case makes one).
    pub(super) fn child(
        &mut self,
        source: &VfsPath,
        entry: Entry,
        destination: &VfsPath,
        made: Option<&mut HashSet<String>>,
    ) -> super::engine::Flow {
        let Some(target_name) = self.fitting_name(source, &entry.name, destination) else {
            return Ok(());
        };
        let path = source.join(&entry.name);
        let target = destination.join(&target_name);
        let plain = !entry.is_dir && entry.link.is_none();
        let first = made.is_some_and(|names| names.insert(target_name.to_lowercase()));
        if plain && first {
            self.fresh = Some(target.clone());
        }
        if super::sides::listed_file(source, &entry) {
            self.listed = Some((path.clone(), entry));
        }
        self.item(&path, &target)
    }

    /// Whether `destination` is to be written anew without a look first ([`Run::child`]).
    pub(super) fn fresh_target(&mut self, destination: &VfsPath) -> bool {
        self.fresh.take().is_some_and(|fresh| fresh == *destination)
    }

    /// `source` read as its copy at `destination` is written: as text when the settings say so, at
    /// most the speed limit when `paced` (a read back for Verify is not).
    pub(super) fn open_source(
        &self,
        source: &VfsPath,
        destination: &VfsPath,
        paced: bool,
    ) -> io::Result<Box<dyn Read + Send>> {
        let inner = provider_for(source)?.open_read(source)?;
        let Some(settings) = self.server() else {
            return Ok(inner);
        };
        let text = self
            .written_as_text(source, destination)
            .then(|| TextMode::new(destination.as_local().is_some()));
        let limit = if paced { settings.speed_limit } else { 0 };
        Ok(shaping::shaped(inner, text, limit, self.host.stop_flag()))
    }

    /// Whether the copy of `source` at `destination` is written as text: its size is not its source's.
    pub(super) fn written_as_text(&self, source: &VfsPath, destination: &VfsPath) -> bool {
        let Some(settings) = self.server() else {
            return false;
        };
        let download = destination.as_local().is_some();
        // Between a disk and a server only: a server's copy to a server keeps its bytes, as WinSCP's;
        // and only where the disk's lines end otherwise than a server's (Windows' CR/LF): a Linux disk's
        // LF is the server's already (far2l's).
        let one_side_local = download != source.as_local().is_some();
        one_side_local && DISK_LINES_DIFFER && goes_as_text(settings, source)
    }

    /// Whether a copy keeps its source's last write time (the settings' "Preserve timestamp").
    pub(super) fn keeps_time(&self) -> bool {
        self.server().is_none_or(|settings| settings.keep_time)
    }

    /// The rights an upload gives `written`: the settings', a folder's with X where it has R.
    pub(super) fn server_rights(&self, written: &VfsPath, folder: bool) -> Option<u16> {
        let settings = self.server().filter(|_| written.as_local().is_none())?;
        let rights = settings.rights?;
        Some(match folder && settings.add_x {
            true => rights | ((rights & 0o444) >> 2),
            false => rights,
        })
    }

    /// Whether a failure to give `written` its times and rights is let be ("Ignore permission errors",
    /// WinSCP's `IgnorePermErrors`: the rights and the times go in one call, either of them given); a
    /// server that keeps no times at all (`Unsupported`) with no rights given is still told.
    pub(super) fn ignores_rights_errors(
        &self,
        rights: Option<u16>,
        error: &std::io::Error,
    ) -> bool {
        let refused_time = error.kind() != std::io::ErrorKind::Unsupported;
        self.server().is_some_and(|settings| {
            settings.ignore_rights_errors
                && (rights.is_some() || (settings.keep_time && refused_time))
        })
    }

    /// The marks a copy at `written` takes from its source's: a download's read-only one only when
    /// the settings keep it ("Preserve read-only").
    pub(super) fn server_marks(&self, written: &VfsPath, attributes: Attributes) -> Attributes {
        match self.server() {
            Some(settings) if written.as_local().is_some() && !settings.keep_read_only => {
                attributes.with(Flag::ReadOnly, false)
            }
            _ => attributes,
        }
    }

    /// An upload's source on a disk loses its archive mark ("Clear 'Archive' attribute"); a failure goes
    /// into the report.
    pub(super) fn clear_archive(&mut self, source: &VfsPath, written: &VfsPath, entry: &Entry) {
        let clears = self.server().is_some_and(|settings| settings.clear_archive);
        if !clears || written.as_local().is_some() || !entry.attributes.has(Flag::Archive) {
            return;
        }
        let Some(disk) = source.as_local() else {
            return;
        };
        let cleared = entry.attributes.with(Flag::Archive, false);
        if let Err(error) = files::set_attributes(disk, cleared) {
            self.not_kept(source, super::metadata::ATTRIBUTES, error);
        }
    }
}

/// Whether `source` goes as text: all, none, or those its name matches the settings' masks of.
pub(super) fn goes_as_text(settings: &TransferSettings, source: &VfsPath) -> bool {
    match &settings.text {
        Text::Off => false,
        Text::All => true,
        Text::Masks(masks) => {
            let name = source.file_name().unwrap_or_default();
            FileMask::parse_with(masks, &|_| None, "").is_some_and(|mask| mask.matches(&name))
        }
    }
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
