//! The C ABI between nova-commander and its plugins (ADR-0004 §7, ADR-0016): plain `#[repr(C)]` types and
//! function tables, no dependencies. A plugin library exports [`ENTRY`]; the host calls it with its own table
//! ([`NcHost`]) and gets the plugin's ([`NcPlugin`]). Both tables start with the API version and their size,
//! so either side can tell what the other knows. Strings are UTF-8 as a pointer and a length; what a side
//! hands over stays its own and valid until its next call on the same table (the plugin's strings) or until
//! the call returns (the host's; a text the host answers with: until the plugin's next call to the host).
//!
//! The plugin's functions are called on one thread of the host's for that plugin, one call at a time; the
//! host's functions are called from that thread and may block it (a message waits for the user).

#![no_std]

mod abi;
mod dialog;
mod editor_control;
mod host;
mod menu;
mod messages;
mod panel;
mod panel_control;
mod places;
mod plugin;
mod texts;
mod transfer;
mod window;

pub use abi::ABI;
pub use dialog::*;
pub use editor_control::*;
pub use host::*;
pub use menu::*;
pub use messages::*;
pub use panel::*;
pub use panel_control::*;
pub use places::*;
pub use plugin::*;
pub use texts::*;
pub use transfer::*;
pub use window::*;

/// The version of this ABI. A plugin built for another version is not loaded. 2 (ADR-0019 §5): the host's
/// [`NcHost::progress`] and [`NcHost::cancelled`]; 3 (ADR-0016 §10, addendum P6): the panels
/// ([`NcHost::panel_state`], [`NcHost::panel_items`], [`NcHost::panel_do`]) and what API 2 left; 4 (ADR-0016,
/// addendum P6.6b): the program's confirmations ([`NcHost::confirmation`]); 5 (ADR-0021, the archives):
/// the program's masks ([`NcHost::match_masks`]), an entry's allocated size ([`NcEntry::allocated`]),
/// files written out by the plugin ([`NcPlugin::get`], [`PANEL_GIVES_FILES`]), a stop taken back
/// ([`NcHost::resume`]); 6 (ADR-0016, S6.7): Alt+F7's search in archives ([`OPEN_SEARCH`]); 7 (ADR-0023,
/// S6.4b): the plugin's data folder ([`NcHost::data_folder`]); 8 (ADR-0023, S6.5c): a dialog's box
/// ([`ITEM_BOX`]), an edited copy put back at each save ([`PANEL_PUTS_ON_SAVE`]); 9 (ADR-0023, S6.8a): a
/// copy handed to the program's background tasks ([`NcHost::transfer`]), a written file's end
/// ([`WRITE_END`]) or its abandonment ([`WRITE_ABORT`]); 10 (ADR-0026, S2d.7): the editor's plugins
/// ([`PLACE_EDITOR`], [`NcHost::editor`]); 11 (R7 review A3): the structs' fingerprint in both tables
/// ([`ABI`]); 12 (ADR-0033, L3): the plugin's texts in the language chosen ([`NcHost::texts`],
/// [`NcPlugin::language`]); 13 (ADR-0034, H1d): F1's help topics of a menu and a dialog
/// ([`NcMenu::help`], [`NcDialog::help`]); 14 (ADR-0034, H1e): the editor's keys a plugin takes before
/// the editor does them ([`PLACE_EDITOR_FIRST_KEYS`]); 15 (ADR-0035, U3a): the clipboard's text read
/// ([`NcHost::paste`]), a text written in a code page ([`NcHost::encode`]); 16 (ADR-0037, U5a): a
/// panel's copies by the program ([`PANEL_PROGRAM_COPIES`]) with the plugin's transfer settings
/// ([`NcPlugin::transfer_settings`], [`NcTransferSettings`], [`TRANSFER_ASK`]), the server's sum of a
/// file ([`NcPlugin::checksum`]), the rights set ([`NcTimes::rights`]); 17 (ADR-0038, U6a): a plugin's
/// own window ([`NcHost::window`], [`NcWindow`], [`NcCell`]), its colour roles ([`NcHost::colors`]),
/// the program's viewer and editor on a file ([`NcHost::open_file`]), a plugin's view of a file in F3
/// and the quick view ([`PLACE_VIEW_MASKS`], [`OPEN_VIEW`], [`NcPlugin::view`]); 18 (ADR-0038 §7,
/// U6j): a window's picture in real pixels, sixel or kitty's ([`NcPicture`],
/// [`NcWindowEvent::picture`]); 19 (ADR-0038 §8, U7c): a window of the program's own over the classic
/// console ([`GRAPHICS_WINDOW`]); 20 (ADR-0038 §9, U8b): the quick view's picture in real pixels
/// ([`NcViewPixels`], [`NcPlugin::view`]'s `pixels`), its cells drawn and asked again
/// ([`VIEW_DRAWN_MORE`]); 21 (ADR-0038 §10-11, U10): a picture on the clipboard
/// ([`NcHost::clipboard_picture`]) and over the whole monitor ([`GRAPHICS_SCREEN`],
/// [`NcWindowEvent::screen_width`]); 22 (ADR-0038 §12, U13a): a file of a plugin's panel copied to
/// the disk for the window of the plugin that asks ([`NcHost::panel_file`]); 23 (ADR-0043, U14a): a
/// file's size and date told before it is written ([`NcPlugin::coming`], [`NcComing`]); 24 (U18g,
/// U18j): a name made by a mask ([`NcHost::generate_name`]), a panel whose folders the group selection
/// takes as files ([`PANEL_RAW_SELECTION`]); 25 (U18p): the free space a plugin's panel shows
/// ([`NcPanelInfo::free_size`]), a panel of real names when empty too ([`PANEL_REAL_NAMES`]).
pub const API_VERSION: u32 = 25;

/// The name of the function a plugin library exports: [`EntryFn`].
pub const ENTRY: &str = "nc_plugin_entry";

/// UTF-8 text: `len` bytes from `ptr` (any pointer when `len` is 0).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcStr {
    pub ptr: *const u8,
    pub len: usize,
}

impl NcStr {
    pub const EMPTY: Self = Self {
        ptr: core::ptr::null(),
        len: 0,
    };

    /// `text` as it is (the caller keeps it alive as long as the other side may read it).
    pub const fn new(text: &str) -> Self {
        Self {
            ptr: text.as_ptr(),
            len: text.len(),
        }
    }

    /// The text.
    ///
    /// # Safety
    /// `ptr` points to `len` bytes of valid UTF-8 that live as long as `'a` (or `len` is 0).
    pub unsafe fn as_str<'a>(self) -> &'a str {
        if self.len == 0 || self.ptr.is_null() {
            return "";
        }
        // SAFETY: the caller promises `len` readable bytes of UTF-8 at `ptr` for `'a`.
        unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(self.ptr, self.len)) }
    }
}

/// The function a plugin library exports as [`ENTRY`]: the plugin's table for the host's, null when it
/// cannot start. The table lives until its `release`.
pub type EntryFn = unsafe extern "C" fn(host: *const NcHost) -> *const NcPlugin;
