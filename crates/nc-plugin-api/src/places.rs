//! The places a plugin puts its items in ([`NcPlugin::item_count`](crate::NcPlugin::item_count)): the
//! program's menus, and the capabilities told as places of their own (review R1v E11: every place
//! numbered here, in one module).

/// The program's menus a plugin puts items in ([`NcPlugin::item_count`](crate::NcPlugin::item_count)): "Plugin commands" (F11).
pub const PLACE_COMMANDS: u32 = 0;
/// The drive menu (Alt+F1 / Alt+F2, FAR's `DiskMenuStrings`), under the drives.
pub const PLACE_DISKS: u32 = 1;
/// Options > Plugins configuration (FAR's `PluginConfig`): running an item runs the plugin's configuration
/// (FAR's `ConfigureW`), and a non-empty `panel` answer of [`NcPlugin::run_item`](crate::NcPlugin::run_item) means "the settings
/// changed" (`ConfigureW` returning TRUE: the program reads the plugin's items and its panels again).
pub const PLACE_CONFIG: u32 = 2;
/// Not a menu: its command line prefixes, an item each, without the `:` (FAR's `CommandPrefix`, there
/// split by `:`); `prefix:text` typed in the command line goes to [`NcPlugin::open_command`](crate::NcPlugin::open_command). Not run.
pub const PLACE_PREFIXES: u32 = 3;
/// Not a menu: the masks of the files it opens, an item each, in the program's masks (`*.temp,*.lst`;
/// FAR's plugins check them in `AnalyseW`); Enter or Ctrl+PgDn on such a file goes to
/// [`NcPlugin::open_file`](crate::NcPlugin::open_file). Not run.
pub const PLACE_FILE_MASKS: u32 = 4;
/// Not a menu: one item (its text not read) when the plugin takes Alt+F7's found files (FAR's
/// `SetFindListW`): the results' "Panel" hands them to [`NcPlugin::find_list`](crate::NcPlugin::find_list). Not run.
pub const PLACE_FIND_LIST: u32 = 5;
/// The editor's "Plugin commands" (F11 in the editor; FAR's `PF_EDITOR` items, `OpenW` with
/// `OPEN_EDITOR`; API 10): its item runs with the editor up, which [`NcHost::editor`](crate::NcHost::editor) reads and changes.
pub const PLACE_EDITOR: u32 = 6;

/// [`NcPlugin::item_count`](crate::NcPlugin::item_count)'s place, not a menu: one item (its text not
/// read) when the plugin takes the editor's keys (FAR's `ProcessEditorInputW`, API 10): each key the
/// editor has done goes to [`NcPlugin::editor_key`](crate::NcPlugin::editor_key), the keys after it
/// waiting for its end. Not run.
pub const PLACE_EDITOR_KEYS: u32 = 7;
/// Not a menu either: the names of the editor's keys the plugin takes before the editor does them
/// (FAR's `ProcessEditorInputW` returning TRUE, API 14; HlfViewer's F1 in a help file), an item each:
/// such a key goes to [`NcPlugin::editor_key`](crate::NcPlugin::editor_key) instead of the editor,
/// which does it only when the plugin hands it back with [`EDITOR_PROCESS_INPUT`](crate::EDITOR_PROCESS_INPUT). Only the first
/// plugin that names a key hears it, and a key handed back is not told to the plugins of
/// [`PLACE_EDITOR_KEYS`] (FAR's `ECTL_PROCESSINPUT` runs them all again). Not run.
pub const PLACE_EDITOR_FIRST_KEYS: u32 = 8;
/// Not a menu: the masks of the files the plugin shows its own way (API 17, ADR-0038), an item each, in
/// the program's masks: F3 on such a file goes to [`NcPlugin::open_file`](crate::NcPlugin::open_file)
/// with [`OPEN_VIEW`](crate::OPEN_VIEW) first (Ctrl+Shift+F3 never), the quick view asks
/// [`NcPlugin::view`](crate::NcPlugin::view). Not run.
pub const PLACE_VIEW_MASKS: u32 = 9;
