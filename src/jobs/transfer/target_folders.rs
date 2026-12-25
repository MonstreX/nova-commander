//! FAR's `CreatePath` before a copy (`copy.cpp`): a target typed as a folder (`newdir\`) is made, and so
//! are the folders missing on the way to an item's new name (`sub\deeper\x.txt`), each step with the
//! error question as any other.

use super::engine::{Run, Stopped};
use super::{Request, TargetIs, sides, texts};
use crate::jobs::elevation::Verb;
use crate::vfs::VfsPath;

impl Run<'_> {
    /// Whether the sources go into the target: a folder there, or one typed as a folder and made now.
    /// None when they go nowhere: the folder not made, or several sources and no folder for them (FAR
    /// asked "folder or file?" before: "File" writes each under the one name). A mask names each.
    pub(super) fn target_takes(
        &mut self,
        request: &Request,
        masked: bool,
    ) -> Result<Option<bool>, Stopped> {
        // Into nowhere, each to the device itself.
        if masked || request.target_is == TargetIs::Nul {
            return Ok(Some(false));
        }
        if request.target_is == TargetIs::Folder && !self.make_way(&request.target)? {
            return Ok(None);
        }
        let into = sides::leads_to_folder(&request.target).unwrap_or(false);
        if request.sources.len() > 1 && !into && request.target_is != TargetIs::FileName {
            self.fail(&request.target, &texts::SEVERAL_INTO_FOLDER);
            return Ok(None);
        }
        Ok(Some(into))
    }

    /// `folder` there, made with the folders above it that are missing; false when it is not: a file
    /// stands on the way (FAR's "Cannot create the folder") or a folder's making was skipped.
    pub(super) fn make_way(&mut self, folder: &VfsPath) -> Result<bool, Stopped> {
        let mut missing = Vec::new();
        let mut at = Some(folder.clone());
        while let Some(path) = at {
            match sides::leads_to_folder(&path) {
                Ok(true) => break,
                Ok(false) => {
                    self.fail(&path, &texts::CANNOT_CREATE_FOLDER);
                    return Ok(false);
                }
                Err(_) => {
                    at = path.parent();
                    missing.push(path);
                }
            }
        }
        for path in missing.iter().rev() {
            let made = self.attempt(path, |run| {
                run.elevating(
                    path,
                    Verb::Create,
                    || sides::elevated_make_dir(path),
                    || sides::make_dir(path),
                )
            })?;
            if made.is_none() {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
