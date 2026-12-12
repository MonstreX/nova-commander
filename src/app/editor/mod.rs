//! The editor screen's behaviour (`app::editing` holds the screen itself): its keys and mouse, search and
//! replace, saving, code pages, the code editing mode, syntax highlighting and the text it shows.

pub(super) mod actions;
pub(super) mod code;
pub(super) mod convert;
pub(super) mod found;
pub(super) mod insert;
pub(super) mod mouse;
pub(super) mod replace;
pub(super) mod save;
pub(super) mod save_as;
pub(super) mod save_file;
pub(super) mod search;
pub(super) mod search_form;
pub(super) mod syntax;
pub(super) mod text;
