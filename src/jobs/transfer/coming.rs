//! What a file's target is told before it is written (API 23, ADR-0043): a phone must know its size and
//! its date when the file is made, and can be given neither later.

use std::io;

use super::engine::Run;
use super::sides;
use crate::vfs::{Coming, VfsPath, provider_for};

impl Run<'_> {
    /// The target's provider told of `source`'s copy about to be written at `path`.
    pub(super) fn announce(&mut self, source: &VfsPath, path: &VfsPath) -> io::Result<()> {
        if path.as_local().is_some() {
            return Ok(());
        }
        let (listed, modified) = self.at_hand;
        // A disk's file as it is now: its folder was read a while ago, and it may have grown.
        let now = sides::disk(source).and_then(|path| std::fs::metadata(path).ok());
        let size = now.as_ref().map_or(listed, std::fs::Metadata::len);
        // One of no length may be a system's file that has bytes all the same (Linux's `/proc`).
        let told = now.is_none_or(|now| now.len() > 0 || !now.is_file());
        let coming = Coming {
            size: (told && !self.written_as_text(source, path)).then_some(size),
            modified: modified.filter(|_| self.keeps_time()),
            from_panel: source.same_mount(path),
        };
        provider_for(path)?.announce(path, &coming)
    }
}
