//! Where the system keeps a user's folders, for the links of the drive menu (`app::drive::menu::links`):
//! the special folders by a name of the program's own (`downloads`, the same in the settings on every
//! system), and a path written in the registry where there is one.

pub use super::os::{READS_REGISTRY, SPECIAL_FOLDERS, registry_text, special_folder};
