//! A server's resume (ADR-0037, its plugin's transfer settings; WinSCP's `PartialExt`, `AllowResume`): a
//! file to or from a server goes through `name.filepart` - from where an earlier copy's ends, a failure
//! or a stop keeping it for the next one - and takes its name once whole. Not for a file sent as text
//! (its sizes differ on the two sides), nor for a name too long to take the extension.

use std::io::{self, Read};

use super::engine::Run;
use super::server::goes_as_text;
use super::{shaping, sides};
use crate::vfs::transfer_settings::Resume;
use crate::vfs::{RandomRead, Removal, VfsPath, WriteMode, provider_for};

/// WinSCP's `PartialExt`.
pub(super) const PARTIAL: &str = ".filepart";
/// The longest name a server takes.
const LONGEST_NAME: usize = 255;

impl Run<'_> {
    /// The `.filepart` a copy of `source` (`size` bytes) to `path` goes through, when the settings resume
    /// it: all files, those from the threshold on, none.
    pub(super) fn partial_of(
        &self,
        source: &VfsPath,
        path: &VfsPath,
        size: u64,
    ) -> Option<VfsPath> {
        let settings = self.server()?;
        // A disk's file by its length: `size` may be the room it takes (a sparse or compressed file's
        // blocks on Linux, U5 hardening) and fall under the threshold.
        let size = sides::disk(source)
            .and_then(|path| std::fs::metadata(path).ok())
            .map_or(size, |metadata| metadata.len());
        let allowed = match settings.resume {
            Resume::Off => false,
            Resume::On => true,
            Resume::From(threshold) => size >= threshold,
        };
        let name = path.file_name()?;
        // Bytes: a server's (Linux's) longest name is in UTF-8's, and a disk's UTF-16 units are fewer.
        let fits = name.len() + PARTIAL.len() <= LONGEST_NAME;
        if !allowed || !fits || goes_as_text(settings, source) || has_partial_sibling(source) {
            return None;
        }
        Some(path.parent()?.join(&format!("{name}{PARTIAL}")))
    }

    /// `copy` run with `part` as the `.filepart` its stream resumes.
    pub(super) fn through_partial(
        &mut self,
        part: &VfsPath,
        copy: impl FnOnce(&mut Self) -> io::Result<()>,
    ) -> io::Result<()> {
        self.partial = Some(part.clone());
        let result = copy(self);
        self.partial = None;
        result
    }

    /// `source` written into its `.filepart` `part` from where what it holds ends; what was written
    /// stays when it fails.
    pub(super) fn stream_partial(&mut self, source: &VfsPath, part: &VfsPath) -> io::Result<()> {
        let size = sides::stat(source)?.size;
        let had = partial_start(part, size)?;
        let mode = match had {
            0 => WriteMode::New,
            _ => WriteMode::Append,
        };
        let limit = self.server().map_or(0, |settings| settings.speed_limit);
        let inner = read_from(source, had)?;
        let mut input = shaping::shaped(inner, None, limit, self.host.stop_flag());
        if mode == WriteMode::New {
            self.announce(source, part)?;
        }
        let mut output = provider_for(part)?.open_write(part, mode)?;
        let result = self.pump(&mut input, &mut output, had);
        drop(output);
        result
    }
}

/// `source` has a real `.filepart` beside it, copied as a file of its own: its copy is no earlier copy
/// of `source` to go on with (U5 review: `x.filepart` copied first was appended to and renamed `x`).
fn has_partial_sibling(source: &VfsPath) -> bool {
    let (Some(folder), Some(name)) = (source.parent(), source.file_name()) else {
        return false;
    };
    sides::stat(&folder.join(&format!("{name}{PARTIAL}"))).is_ok()
}

/// Where an earlier copy's `.filepart` ends: what it holds when shorter than the source (`size`); one
/// as long or longer is not the start of this one and goes.
fn partial_start(part: &VfsPath, size: u64) -> io::Result<u64> {
    match sides::stat(part) {
        Ok(entry) if sides::is_real_folder(&entry) => Err(io::ErrorKind::AlreadyExists.into()),
        Ok(entry) if entry.size < size => Ok(entry.size),
        Ok(_) => {
            provider_for(part)?.remove(part, Removal::File)?;
            Ok(0)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(error),
    }
}

/// `source` read from `offset` on: from there where its provider reads anywhere, else read up to it.
fn read_from(source: &VfsPath, offset: u64) -> io::Result<Box<dyn Read + Send>> {
    let provider = provider_for(source)?;
    if offset == 0 {
        return provider.open_read(source);
    }
    match provider.open_random(source) {
        Ok(file) => Ok(Box::new(FromOffset { file, at: offset })),
        Err(error) if error.kind() == io::ErrorKind::Unsupported => {
            let mut reader = provider.open_read(source)?;
            let skipped = io::copy(&mut reader.by_ref().take(offset), &mut io::sink())?;
            if skipped < offset {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            Ok(reader)
        }
        Err(error) => Err(error),
    }
}

/// A file read on from an offset.
struct FromOffset {
    file: Box<dyn RandomRead>,
    at: u64,
}

impl Read for FromOffset {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.file.read_at(self.at, buffer)?;
        self.at += read as u64;
        Ok(read)
    }
}

#[cfg(test)]
#[path = "resume_tests.rs"]
mod tests;
