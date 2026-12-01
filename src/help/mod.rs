//! The program's help (ADR-0034), as FAR's help files (`far/help.cpp`, `FarEng.hlf.m4`): the files
//! beside the program (`NovaEng.hlf`, `NovaRus.hlf`) and a plugin's beside its library, one chosen by
//! the language in its header (`files`); a topic laid out at the window's width as FAR's `ReadHelp`
//! lays it out (`layout`), its lines read for their highlighting, colours and links (`line`), the
//! file searched as F7 searches it (`search`). The window that shows them is the program's (`app`).
//!
//! Depends on the standard library only: the folder and the language come from the caller, a
//! search's matcher too.

mod file;
mod layout;
mod line;
pub mod link;
mod plugins;
mod search;

pub use file::{HelpFile, languages, open};
pub use layout::Page;
pub use line::{Link, Row, Style, links};
pub use plugins::{PLUGIN_CONTENTS, plugins_contents};

/// The topic F1 in the help and Shift+F1 open: the file's contents (FAR's `HelpContents`).
pub const CONTENTS: &str = "Contents";
/// The topic F1 in the help opens: how to use it (FAR's `HelpOnHelpTopic`, `:Help`).
pub const HELP_ON_HELP: &str = "Help";
/// The help files' extension (FAR's `*.hlf`).
pub const EXTENSION: &str = "hlf";

#[cfg(test)]
mod tests;
