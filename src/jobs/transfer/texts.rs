//! What a copy or a move tells of an item it left out, in the language chosen (ADR-0033; review R1v
//! D6: they were fixed English).

use crate::lang::{Msg, msg};

pub(super) const FOLDER_EXISTS: Msg = msg!(JobFolderExists, "a folder with this name exists");
pub(super) const FILE_EXISTS: Msg = msg!(JobFileExists, "a file with this name exists");
/// FAR's `MCopyCannotCreateFolder`: a file stands where a folder of the target's way is to be made.
pub(super) const CANNOT_CREATE_FOLDER: Msg = msg!(
    JobCannotCreateFolder,
    "cannot create the folder: a file with this name exists"
);
pub(super) const ONTO_ITSELF: Msg = msg!(JobOntoItself, "cannot be copied or moved onto itself");
pub(super) const INTO_ITSELF: Msg = msg!(
    JobIntoItself,
    "a folder cannot be copied or moved into itself"
);
pub(super) const ONLY_ON_DISK: Msg = msg!(JobLinksOnDisk, "links are made only on a disk");
pub(super) const SEVERAL_INTO_FOLDER: Msg = msg!(
    JobSeveralIntoFolder,
    "is not an existing folder; several items can only go into a folder"
);
pub(super) const NO_NAME: Msg = msg!(JobNoName, "has no name");
/// `{0}`: the name a provider gave.
pub(super) const NOT_A_NAME: Msg = msg!(JobNotAName, "\"{0}\" cannot be a name there");
pub(super) const LINK_NOT_BETWEEN: Msg = msg!(
    JobLinkNotBetween,
    "a link cannot be copied between these places"
);
pub(super) const LINK_NOT_APPENDED: Msg =
    msg!(JobLinkNotAppended, "a link cannot be appended to a file");
