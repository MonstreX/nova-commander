//! "Copy contents of symbolic links" (ADR-0009 §10): a link is walked as what it leads to, the copy is
//! a file or a folder of its own. A link back to a folder being copied is reported and left out. As in
//! FAR, a move takes only the link away: what it leads to stays where it is
//! (`ScanTree::InsideReparsePoint`). far2l's "Smartly copy link or target file" (`copy.cpp`'s
//! `COPY_SYMLINK_SMART`) walks only the links that would lead out of what is copied.

use std::path::{Component, Path, PathBuf};

use super::engine::{Flow, Run};
use super::sides;
use crate::vfs::{Entry, VfsPath};

impl Run<'_> {
    /// Whether the link at hand is to be walked: only a disk holds links to follow; "Smart" walks one
    /// it would not keep ([`Run::smart_keeps`]).
    pub(super) fn follows(&self, source: &VfsPath, destination: &VfsPath, entry: &Entry) -> bool {
        let keep = &self.request.keep;
        entry.points_elsewhere()
            && sides::disk(source).is_some()
            && (keep.link_contents || (keep.smart_links && !self.smart_keeps(source, destination)))
    }

    /// far2l's smart choice (`copy_sym_link`): a link stays a link when it leads nowhere, when what it
    /// leads to is among the selected objects or inside one, or when its copy stays in its folder.
    fn smart_keeps(&self, source: &VfsPath, destination: &VfsPath) -> bool {
        let Some(link) = sides::disk(source) else {
            return true;
        };
        let same_folder =
            sides::disk(destination).is_some_and(|copy| copy.parent() == link.parent());
        same_folder || std::fs::metadata(&link).is_err() || self.copied_too(&link).is_some()
    }

    /// What the link `link` leads to, when it is copied too (far2l's `IsSymlinkTargetAlsoCopied`).
    fn copied_too(&self, link: &Path) -> Option<PathBuf> {
        let target = std::fs::canonicalize(link).ok()?;
        // A selected object's real place, itself not followed: a selected link is the link.
        let real_place = |source: PathBuf| {
            let folder = std::fs::canonicalize(source.parent()?).ok()?;
            Some(folder.join(source.file_name()?))
        };
        let copied = (self.request.sources.iter())
            .filter_map(sides::disk)
            .filter_map(real_place)
            .any(|source| target.starts_with(source));
        copied.then_some(target)
    }

    /// "Smart"'s new target for the copy of `source`: a link to a full path inside what is copied leads
    /// to the copy of what it leads to, by the relative path between the two (far2l's `CopySymLink`); a
    /// relative one is copied as it is (`None`).
    pub(super) fn smart_target(&self, source: &VfsPath) -> Option<PathBuf> {
        if !self.request.keep.smart_links || self.request.keep.link_contents {
            return None;
        }
        let link = sides::disk(source)?;
        if !std::fs::read_link(&link).ok()?.is_absolute() {
            return None;
        }
        let target = self.copied_too(&link)?;
        let folder = std::fs::canonicalize(link.parent()?).ok()?;
        Some(relative_path(&folder, &target))
    }

    /// Whether what is at hand may be moved: never what lies behind a link.
    pub(super) fn moves(&self) -> bool {
        self.request.move_ && self.inside_links == 0
    }

    pub(super) fn link_contents(&mut self, source: &VfsPath, destination: &VfsPath) -> Flow {
        let Some(leads_to) = self.attempt(source, |_| sides::followed(source))? else {
            return Ok(());
        };
        if leads_to.is_dir && !self.may_walk(source, destination) {
            return Ok(());
        }
        let before = std::mem::take(&mut self.incomplete);
        self.inside_links += 1;
        let walked = if leads_to.is_dir {
            self.dir(source, destination, &leads_to)
        } else {
            self.file(source, destination, &leads_to)
        };
        self.inside_links -= 1;
        walked?;
        let complete = !self.incomplete;
        self.incomplete |= before;
        if complete && self.moves() {
            self.attempt(source, |run| run.remove_link(source))?;
        }
        Ok(())
    }

    /// A folder walked, its place noted while links are followed (a link back to it is left out). A
    /// move stops at a folder another file system is mounted on: what is mounted is not the folder's to
    /// take away (the user unmounts it first).
    pub(super) fn dir(&mut self, source: &VfsPath, destination: &VfsPath, entry: &Entry) -> Flow {
        if self.moves() && crate::vfs::local::is_mount_point(source) {
            self.fail(source, &crate::vfs::local::mounted_here().to_string());
            return Ok(());
        }
        let keep = &self.request.keep;
        let place = (keep.link_contents || keep.smart_links)
            .then(|| sides::identity(source))
            .flatten();
        self.walking.extend(place);
        let walked = self.walk_dir(source, destination, entry);
        if place.is_some() {
            self.walking.pop();
        }
        walked
    }

    /// A link back to a folder on the way here would go on for ever, one into the folder being written
    /// to would copy the copy.
    fn may_walk(&mut self, source: &VfsPath, destination: &VfsPath) -> bool {
        if sides::identity(source).is_some_and(|place| self.walking.contains(&place)) {
            let text = crate::lang::msg!(
                JobLeadsBack,
                "leads back to a folder being copied; left out"
            );
            self.fail(source, &text);
            return false;
        }
        if sides::leads_inside(source, destination) {
            self.fail_itself(source, &super::texts::INTO_ITSELF);
            return false;
        }
        true
    }
}

/// `target` as a path from the folder `from`: `..` for each of `from`'s names past the two's common
/// beginning, then the rest of `target` (both full, real paths).
pub(super) fn relative_path(from: &Path, target: &Path) -> PathBuf {
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = target.components().collect();
    let common = (from.iter().zip(&to))
        .take_while(|(one, other)| one == other)
        .count();
    let mut relative: PathBuf =
        std::iter::repeat_n(Component::ParentDir, from.len() - common).collect();
    relative.extend(&to[common..]);
    if relative.as_os_str().is_empty() {
        relative.push(".");
    }
    relative
}
