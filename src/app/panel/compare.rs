//! Commands > Compare folders (FAR's `FileList::CompareDir`, `far/filelist.cpp`; on Linux far2l's,
//! `panels/filelist.cpp`): every file of both panels is marked, then each file found on the other panel
//! by its name with the same time and size, or a newer one there, is unmarked. What stays marked is
//! only on one side or newer there. Folders are not compared; nothing is read but the panels' lists.

use std::cmp::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use super::Panel;
use crate::platform::files::{NAMES_DIFFER_BY_CASE, same_path};
use crate::vfs::Entry;

/// 100 ns steps from 1601 to 1970: a time as Windows' `FILETIME` counts it.
const FILETIME_TO_UNIX: i128 = 116_444_736_000_000_000;

impl Panel {
    /// Compares this panel (the active one) with `other`; `fat_times`: either keeps FAT's times.
    /// Windows follows FAR: names case aside, files against files only. Linux follows far2l: names by
    /// case (its "Case sensitive compare/select" on, as it starts), and every entry of the active panel
    /// against every entry of the other, so a folder and a file of one name are compared by time too.
    pub(in crate::app) fn compare_with(&mut self, other: &mut Panel, fat_times: bool) {
        let far2l = NAMES_DIFFER_BY_CASE;
        self.mark_files_only();
        other.mark_files_only();
        // A plugin's panel may show one name twice; a disk's folder cannot.
        let once = other.path.as_local().is_some();
        for one in 0..self.entries.len() {
            if !far2l && !self.selected.contains(&self.entries[one].name) {
                continue;
            }
            for two in 0..other.entries.len() {
                if !far2l && !other.selected.contains(&other.entries[two].name) {
                    continue;
                }
                let (this, that) = (&self.entries[one], &other.entries[two]);
                if !same_path(point_to_name(&this.name), point_to_name(&that.name)) {
                    continue;
                }
                let order = written(this, that, fat_times);
                if order == Ordering::Equal && this.size != that.size {
                    continue;
                }
                if order != Ordering::Greater {
                    self.select_index(one, false);
                }
                if order != Ordering::Less {
                    other.select_index(two, false);
                }
                if once {
                    break;
                }
            }
        }
        self.selection_changed();
        other.selection_changed();
    }

    /// FAR's `Select(i, !directory)` over the whole list: files marked, folders not (".." never).
    fn mark_files_only(&mut self) {
        for index in 0..self.entries.len() {
            let file = !self.entries[index].is_dir;
            self.select_index(index, file);
        }
    }
}

/// FAR's `PointToName`: the name after the last separator (a plugin's item may carry a path).
fn point_to_name(name: &str) -> &str {
    name.rsplit(std::path::is_separator).next().unwrap_or(name)
}

/// How `this`'s last write compares with `that`'s: exactly (in Windows' 100 ns steps, as FAR and far2l
/// keep times), or with FAT's times as FAR's `compare_fat_write_time` - one even second rounded up, or
/// one whole second rounded down (an FTP server's), is the same time. A time not known is the oldest.
fn written(this: &Entry, that: &Entry, fat_times: bool) -> Ordering {
    let (Some(first), Some(second)) = (filetime(this.modified), filetime(that.modified)) else {
        return this.modified.cmp(&that.modified);
    };
    if fat_times {
        let even = |time: i128| (time * 100 + 2_000_000_000 - 1).div_euclid(2_000_000_000);
        let whole = |time: i128| time.div_euclid(10_000_000);
        if even(first) == even(second) || whole(first) == whole(second) {
            return Ordering::Equal;
        }
    }
    first.cmp(&second)
}

/// A time in `FILETIME`'s 100 ns steps since 1601, what is finer cut off.
fn filetime(time: Option<SystemTime>) -> Option<i128> {
    let steps = match time?.duration_since(UNIX_EPOCH) {
        Ok(after) => i128::try_from(after.as_nanos() / 100).ok()?,
        Err(before) => -i128::try_from(before.duration().as_nanos().div_ceil(100)).ok()?,
    };
    Some(steps + FILETIME_TO_UNIX)
}

#[cfg(test)]
#[path = "compare_tests.rs"]
mod tests;
