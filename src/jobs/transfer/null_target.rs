//! FAR's copy to `nul` (`copy.cpp`, `FCOPY_COPYTONUL`): a check that everything can be read. Each file
//! is read whole and written nowhere, with the progress, the cancel and the error question of a copy;
//! a folder is walked for its files and made nowhere; a link is left as it is unless "Copy contents of
//! symbolic links" reads what it leads to. Nothing is moved: the program turns a move into a copy.

use std::io;

use super::engine::{Flow, Run, Stopped};
use crate::vfs::{Entry, VfsPath, provider_for};

impl Run<'_> {
    /// `source` (its entry `entry`) read into nowhere.
    pub(super) fn read_for_nul(&mut self, source: &VfsPath, entry: &Entry) -> Flow {
        // Empty files read no chunk: the cancel is looked at before each.
        if self.host.cancelled() {
            self.stopped = true;
            return Err(Stopped);
        }
        let follow = self.request.keep.link_contents;
        if entry.points_elsewhere() && !follow {
            return Ok(());
        }
        if entry.is_dir {
            return self.folder_to_nul(source);
        }
        let target = self.request.target.clone();
        let base = self.start_file(source, &target, entry.size);
        let read = self.attempt(source, |run| {
            let mut input = provider_for(source)?.open_read(source)?;
            run.pump(&mut input, &mut io::sink(), 0)
        })?;
        self.incomplete |= read.is_none();
        let size = entry.size;
        self.host.progress(&mut |progress| {
            progress.files_done += 1;
            progress.bytes_done = base + size;
            progress.file_done = size;
        });
        Ok(())
    }

    fn folder_to_nul(&mut self, folder: &VfsPath) -> Flow {
        let stop = self.host.stop_flag();
        let Some(entries) = self.attempt(folder, |_| super::sides::entries(folder, &stop))? else {
            return Ok(());
        };
        for entry in entries {
            if self.request.filters_out(&entry) {
                continue;
            }
            self.read_for_nul(&folder.join(&entry.name), &entry)?;
        }
        Ok(())
    }
}
