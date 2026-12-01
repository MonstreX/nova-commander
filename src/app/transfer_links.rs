//! The links' parts of the copy and link dialogs: Alt+F6's "Link type" (FAR's five kinds, far2l's two on
//! Unix) and F5's links (FAR's "Copy contents of symbolic links", far2l's "With symlinks" list on Unix).

use super::super::form::{Control, Form, Item, ListLine};
use super::LINK_CONTENTS;
use crate::lang::{Msg, msg};
use crate::platform::files::NewLink;

/// "Link type" in FAR's order (`MLinkType*`).
const WINDOWS_LINK_TYPES: [(Msg, NewLink); 5] = [
    (msg!(LinkTypeHardlink, "&hard link"), NewLink::Hard),
    (
        msg!(LinkTypeJunction, "directory &junction"),
        NewLink::Junction,
    ),
    (msg!(LinkTypeSymlink, "&symbolic link"), NewLink::Symbolic),
    (
        msg!(LinkTypeSymlinkFile, "symbolic link (&file)"),
        NewLink::SymbolicFile,
    ),
    (
        msg!(LinkTypeSymlinkDirectory, "symbolic link (fol&der)"),
        NewLink::SymbolicFolder,
    ),
];

/// far2l's two (`LinkTypeItems`, review of the Linux implementation D6).
const UNIX_LINK_TYPES: [(Msg, NewLink); 2] = [
    (msg!(LinkTypeHardlink, "&hard link"), NewLink::Hard),
    (msg!(LinkTypeSymlink, "&symbolic link"), NewLink::Symbolic),
];

/// "Link type"'s lines on this system.
pub fn link_types() -> &'static [(Msg, NewLink)] {
    if crate::platform::files::WINDOWS_LINK_KINDS {
        &WINDOWS_LINK_TYPES
    } else {
        &UNIX_LINK_TYPES
    }
}

/// The line "Link type" opens on: FAR's hard link for files, a junction for folders; far2l's symbolic
/// link always (its `MakeLinkSuggestSymlinkAlways` 1).
pub(super) fn first_link_type(files: bool) -> usize {
    if crate::platform::files::WINDOWS_LINK_KINDS {
        usize::from(!files)
    } else {
        1
    }
}

/// far2l's "With symlinks" lines (`LinkCopyAsIs`, `LinkCopySmart`, `LinkCopyContent`), the smart one its
/// default, at FAR's "Copy contents of symbolic links" (review of the Linux implementation D5).
const SYMLINK_LINES: [Msg; 3] = [
    msg!(TrAlwaysCopyLink, "Always copy &link"),
    msg!(
        TrSmartlyCopyLinkOrTarget,
        "&Smartly copy link or target file"
    ),
    msg!(TrAlwaysCopyTargetFile, "Always copy target &file"),
];

/// The links' choice as (contents, smart): FAR's check box, or far2l's list.
pub(super) fn link_choice(form: &Form) -> (bool, bool) {
    match form.control(LINK_CONTENTS) {
        Some(Control::DropDown { chosen, .. }) => (*chosen == 2, *chosen == 1),
        _ => (form.is_checked(LINK_CONTENTS), false),
    }
}

/// far2l's "With symlinks" list put at `line`, its `HowCopySymlink` as last left (review R7L); nothing
/// with FAR's check box.
pub(super) fn choose_link_line(form: &mut Form, line: usize) {
    if let Some(Control::DropDown { chosen, .. }) = form.control_mut(LINK_CONTENTS) {
        *chosen = line.min(SYMLINK_LINES.len() - 1);
    }
}

/// The "With symlinks" line chosen, to be kept; none with FAR's check box.
pub(super) fn link_line(form: &Form) -> Option<usize> {
    match form.control(LINK_CONTENTS) {
        Some(Control::DropDown { chosen, .. }) => Some(*chosen),
        _ => None,
    }
}

/// FAR's "Copy contents of symbolic links", or far2l's "With symlinks" list (its title after the
/// dialog's other items, so FAR's places of theirs stay).
pub(super) fn link_item() -> (Item, Option<Item>) {
    if !crate::platform::files::LINK_COPY_CHOICE {
        let check = Control::Check {
            label: msg!(CopySymLinkContents, "Cop&y contents of symbolic links").to_string(),
            checked: false,
        };
        return (Item::new(5, 9, check), None);
    }
    let list = Control::DropDown {
        lines: (SYMLINK_LINES.iter())
            .map(|line| ListLine::Choice((*line).to_string()))
            .collect(),
        chosen: 1,
        open: None,
        caption: None,
        bottom_title: None,
    };
    let title = Item::new(
        5,
        9,
        Control::Text(msg!(TrWithSymlinks, "With symlinks:").to_string()),
    );
    (Item::new(29, 9, list).wide(42), Some(title))
}
