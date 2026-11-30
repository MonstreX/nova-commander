//! What "Set" changes on one object, in FAR's order (`process_single_file`).

use std::time::SystemTime;

use super::UnixRequest;
use super::times::row_times;
use crate::jobs::elevation::Verb;
pub use crate::platform::files::Setting as Change;
use crate::platform::files::{FileProperties, FileTimes, Flag};

/// FAR's `MSetAttr...CannotFor` (`MCopyCannotCreateLink` for a link's target).
pub fn failure(change: &Change) -> &'static str {
    match change {
        Change::LinkTarget(_) => "Cannot create the link",
        Change::Owner(_) => "Cannot set owner for",
        Change::Compressed(_) => "Cannot set attribute COMPRESSED for",
        Change::Encrypted(_) => "Cannot set attribute ENCRYPTED for",
        Change::Sparse(_) => "Cannot set attribute SPARSE for",
        Change::RemoveReparsePoint => "Cannot remove reparse point for",
        Change::Attributes(_) | Change::Mode(_) | Change::Immutable(_) | Change::Append(_) => {
            "Cannot set attributes for"
        }
        Change::Times(_) => "Cannot set file time for",
        Change::Group(_) => "Cannot set group for",
    }
}

/// Why FAR's "Access denied" wants the rights for a change (`elevation.cpp`): the calls that open the
/// file through the helper ask "to open", the others say what they do.
pub fn verb(change: &Change) -> Verb {
    match change {
        Change::Owner(_) | Change::Group(_) => Verb::SetOwner,
        Change::Encrypted(true) => Verb::Encrypt,
        Change::Encrypted(false) => Verb::Decrypt,
        Change::Attributes(_) | Change::Mode(_) | Change::Immutable(_) | Change::Append(_) => {
            Verb::SetAttributes
        }
        Change::LinkTarget(_)
        | Change::Compressed(_)
        | Change::Sparse(_)
        | Change::RemoveReparsePoint
        | Change::Times(_) => Verb::Open,
    }
}

/// FAR's `process_single_file` for one object: `wanted` in [`Flag::ALL`]'s order (`None` leaves it),
/// `owner` blank leaves it, `time` gives a line's new time from the object's own.
pub fn changes(
    properties: &FileProperties,
    wanted: &[Option<bool>],
    owner: &str,
    time: impl Fn(usize, Option<SystemTime>) -> Option<SystemTime>,
) -> Vec<Change> {
    let mut changes = Vec::new();
    let current_owner = properties.owner.as_deref().unwrap_or_default();
    if !owner.is_empty() && !owner.eq_ignore_ascii_case(current_owner) {
        changes.push(Change::Owner(owner.to_string()));
    }
    let current = properties.attributes;
    let new = (Flag::ALL.iter().zip(wanted)).fold(current, |new, (flag, state)| match state {
        Some(on) => new.with(*flag, *on),
        None => new,
    });
    let changed = |flag: Flag| new.has(flag) != current.has(flag);
    if changed(Flag::Compressed) {
        changes.push(Change::Compressed(new.has(Flag::Compressed)));
    }
    if changed(Flag::Encrypted) {
        changes.push(Change::Encrypted(new.has(Flag::Encrypted)));
    }
    if changed(Flag::Sparse) && !current.is_directory() {
        changes.push(Change::Sparse(new.has(Flag::Sparse)));
    }
    if changed(Flag::ReparsePoint) && current.has(Flag::ReparsePoint) {
        changes.push(Change::RemoveReparsePoint);
    }
    let own = [
        Flag::Compressed,
        Flag::Encrypted,
        Flag::Sparse,
        Flag::ReparsePoint,
    ];
    if (Flag::ALL.iter()).any(|flag| !own.contains(flag) && changed(*flag)) {
        changes.push(Change::Attributes(new));
    }
    changes.extend(new_times(properties, time));
    changes
}

/// The lines' new times that differ from the object's own (write, creation, access, change).
fn new_times(
    properties: &FileProperties,
    time: impl Fn(usize, Option<SystemTime>) -> Option<SystemTime>,
) -> Option<Change> {
    let originals = row_times(&properties.times);
    let mut new_times = [None; 4];
    for (row, original) in originals.iter().enumerate() {
        new_times[row] = time(row, *original).filter(|new| Some(*new) != *original);
    }
    let [modified, created, accessed, changed] = new_times;
    new_times
        .iter()
        .any(Option::is_some)
        .then_some(Change::Times(FileTimes {
            created,
            accessed,
            modified,
            changed,
        }))
}

/// The permission bits of an object (far2l's `FileMode`): read with it, or as its folder listed it.
fn current_mode(properties: &FileProperties) -> u32 {
    properties.unix.as_ref().map_or_else(
        || properties.attributes.unix_mode() & 0o7777,
        |unix| unix.mode,
    )
}

/// far2l's changes of one object (`ShellSetFileAttributes`): the owner, the group, the access and
/// modification times, the permissions (`(mode | set) & !clear`), then chattr's flags, last as an
/// immutable file refuses everything else. A blank owner or group leaves it; one unread (an object
/// inside a folder) is given.
pub fn unix_changes(
    properties: &FileProperties,
    owner: &str,
    unix: &UnixRequest,
    time: impl Fn(usize, Option<SystemTime>) -> Option<SystemTime>,
) -> Vec<Change> {
    let mut changes = Vec::new();
    if !owner.is_empty() && properties.owner.as_deref() != Some(owner) {
        changes.push(Change::Owner(owner.to_string()));
    }
    let facts = properties.unix.as_ref();
    let group = facts.and_then(|facts| facts.group.as_deref());
    if !unix.group.is_empty() && group != Some(unix.group.as_str()) {
        changes.push(Change::Group(unix.group.clone()));
    }
    changes.extend(new_times(properties, time));
    let mode = current_mode(properties);
    let new = (mode | unix.set_mode) & !unix.clear_mode;
    if new != mode {
        changes.push(Change::Mode(new));
    }
    let flags = facts.and_then(|facts| facts.flags);
    if let Some(on) = unix.immutable
        && flags.is_none_or(|flags| flags.immutable != on)
    {
        changes.push(Change::Immutable(on));
    }
    if let Some(on) = unix.append
        && flags.is_none_or(|flags| flags.append != on)
    {
        changes.push(Change::Append(on));
    }
    changes
}
