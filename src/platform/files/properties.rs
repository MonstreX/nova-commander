//! What Ctrl+A shows and changes of one file (ADR-0011, FAR's `far/setattr.cpp`): its attributes, its four
//! times, its owner, what kind of link it is and where it leads, its other names (hard links). Each
//! setter does one thing; the order of changes is the caller's (FAR's `process_single_file`). On Unix
//! the dialog is far2l's (`far2l/src/setattr.cpp`): the permissions, owner and group, chattr's flags.

use super::{Attributes, FileTimes, LinkKind};

/// One file as the "Attributes" dialog reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileProperties {
    pub attributes: Attributes,
    /// Write, creation, access and change; one the system does not keep is `None`.
    pub times: FileTimes,
    /// `DOMAIN\name` (the SID's text when no account has it); on Unix the user's name; `None` when it
    /// cannot be read (on Unix: no user has the number).
    pub owner: Option<String>,
    pub link: Option<LinkFacts>,
    /// Every name of a file that has more than one (hard links), full paths; empty otherwise.
    pub names: Vec<String>,
    /// How many names the file has (1 for most).
    pub name_count: u32,
    /// What only Unix has; `None` on Windows.
    pub unix: Option<UnixFacts>,
}

/// What far2l's dialog shows of a Unix file. As far2l, of what a link leads to: a link's own
/// permissions mean nothing and cannot be changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnixFacts {
    /// The permission bits with set-user-ID, set-group-ID and sticky (`0o7777`).
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    /// The group's name; `None` when no group has the number.
    pub group: Option<String>,
    /// chattr's flags; `None` when they cannot be read (the file system keeps none, a device).
    pub flags: Option<FsFlags>,
}

/// chattr's flags far2l's dialog shows ("Attributes / Flags").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FsFlags {
    pub immutable: bool,
    pub append: bool,
}

/// The system's users and groups, for far2l's owner and group lists (`ListPwGrEnt`): each number with
/// its name. Empty where there are none (Windows).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Accounts {
    pub users: Vec<(u32, String)>,
    pub groups: Vec<(u32, String)>,
}

/// A link, a volume mount point or another reparse point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkFacts {
    pub kind: LinkKind,
    /// Where it leads, in FAR's form (`C:\x`; a volume's `\?\Volume{...}\`); empty when the system
    /// does not say (an unknown reparse point).
    pub target: String,
    /// A volume mounted there (FAR's "Volume:"), also a drive's root.
    pub volume: bool,
    /// Whether the system said where it leads (FAR's `KnownReparseTag`): an unknown reparse point is
    /// shown by its tag's name.
    pub known: bool,
    /// A symbolic link or a junction: its target may be changed in the dialog (FAR's
    /// `IsEditableReparsePoint`).
    pub editable: bool,
}
