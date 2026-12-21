//! What a plugin gives the host ([`NcPlugin`]): what it tells about itself, its functions, and the modes
//! and error codes of its panel's calls.

use core::ffi::c_void;

use crate::*;

/// What a plugin tells about itself (FAR's "Plugin information": title, description, author, version).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcPluginInfo {
    pub title: NcStr,
    pub description: NcStr,
    pub author: NcStr,
    pub version: NcStr,
}

/// What a plugin gives the host: its version, its state and its functions. Every function is called with
/// the table's own `state`, one call at a time, never after `release`: that is what makes each call safe.
#[repr(C)]
pub struct NcPlugin {
    pub api_version: u32,
    /// `size_of::<NcPlugin>()` of the plugin's build.
    pub size: usize,
    /// [`ABI`] of the plugin's build.
    pub abi: u64,
    /// The plugin's own, handed back with every call.
    pub state: *mut c_void,
    pub info: unsafe extern "C" fn(state: *mut c_void) -> NcPluginInfo,
    /// How many items it puts in the program's menu `place` (`PLACE_*`; another place: none).
    pub item_count: unsafe extern "C" fn(state: *mut c_void, place: u32) -> usize,
    /// The item `index` of `place` (below the last [`NcPlugin::item_count`] of that place).
    pub item: unsafe extern "C" fn(state: *mut c_void, place: u32, index: usize) -> NcStr,
    /// Runs the item `index` of `place`, chosen by the user. 0: done, other: it failed (a panic caught, an
    /// error it reported), why in [`NcPlugin::last_error`]. Done, a non-empty `panel` (written by the
    /// plugin, the host's empty before) names the instance of a panel of the plugin to open at its root
    /// (FAR's `OpenW` returning a panel); for [`PLACE_CONFIG`] it means the settings changed.
    pub run_item: unsafe extern "C" fn(
        state: *mut c_void,
        place: u32,
        index: usize,
        panel: *mut NcStr,
    ) -> i32,
    /// Why the last call failed.
    pub last_error: unsafe extern "C" fn(state: *mut c_void) -> NcStr,
    /// The last call: the plugin frees its state and this table, and ends any thread it started.
    pub release: unsafe extern "C" fn(state: *mut c_void),
    /// The folder `path` (`/`-separated, absolute) of the panel `instance`: `*count` entries at `*entries`,
    /// valid until the plugin's next call. 0: read, else an `ERROR_*` code and why in `last_error`.
    pub list: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        entries: *mut *const NcEntry,
        count: *mut usize,
    ) -> i32,
    /// What the panel `instance` shows at `path` besides its entries (FAR's `GetOpenPanelInfo`), valid
    /// until the plugin's next call.
    pub panel_info:
        unsafe extern "C" fn(state: *mut c_void, instance: NcStr, path: NcStr) -> NcPanelInfo,
    /// The panel `instance` is no longer shown (FAR's `ClosePanel`).
    pub close_panel: unsafe extern "C" fn(state: *mut c_void, instance: NcStr),
    /// One entry of the panel `instance`: `*entry` (its name valid until the plugin's next call). The
    /// root `/` is a folder with an empty name.
    pub stat: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        entry: *mut NcEntry,
    ) -> i32,
    /// Up to `size` bytes of the file `path` from `offset` into `buffer` (the host's), `*done` of them;
    /// fewer only at the file's end (0 past it).
    pub read: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        offset: u64,
        buffer: *mut u8,
        size: usize,
        done: *mut usize,
    ) -> i32,
    /// `size` bytes of `data` written to the file `path`: `WRITE_NEW` makes it (never over an existing
    /// entry: `ERROR_EXISTS`), `WRITE_APPEND` adds them at its end. A file copied in comes as one
    /// `WRITE_NEW` (maybe of no bytes) and `WRITE_APPEND`s, then (API 9) one call of no bytes: `WRITE_END`
    /// when the file is whole - a plugin that streams it to a server finishes it there, its failure the
    /// copy's - or `WRITE_ABORT` when its copy failed or stopped - what was kept for it let go, never
    /// sent as the file (the program removes what was made).
    pub write: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        mode: u32,
        data: *const u8,
        size: usize,
    ) -> i32,
    /// Makes the folder `path` (its parent exists; an entry of that name: `ERROR_EXISTS`).
    pub make_dir: unsafe extern "C" fn(state: *mut c_void, instance: NcStr, path: NcStr) -> i32,
    /// Renames `from` to `to` in the panel `instance`; an existing `to` is replaced only with a non-zero
    /// `replace` (else `ERROR_EXISTS`).
    pub rename: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        from: NcStr,
        to: NcStr,
        replace: u32,
    ) -> i32,
    /// Removes one entry: `REMOVE_FILE` a file, `REMOVE_FOLDER` an empty folder (FAR's `DeleteFiles`).
    pub remove:
        unsafe extern "C" fn(state: *mut c_void, instance: NcStr, path: NcStr, how: u32) -> i32,
    /// A key the panel `instance` names in [`NcPanelInfo::keys`] pressed on it at `path` (FAR's
    /// `ProcessPanelInput`, the program never waiting for it), as `*event` tells it. Not a quiet call:
    /// the plugin may show windows. What the program then does is in `*answer` (`KEY_*`).
    pub panel_key: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        event: *const NcKeyEvent,
        answer: *mut NcKeyAnswer,
    ) -> i32,
    /// The files and folders on a disk `*put` names copied or moved into the folder `path` of a panel
    /// that takes paths ([`PANEL_TAKES_PATHS`], FAR's `PutFiles`): the plugin takes them as it does
    /// (TmpPanel adds references, an archive is written anew with them); the host removes nothing after
    /// it. Not a panel's quiet call: the plugin may show windows. 0 done, [`ERROR_CANCELLED`] stopped by
    /// the user, else why in `last_error` (API 5: the request in a struct, with FAR's operation mode).
    pub put: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        put: *const NcPut,
    ) -> i32,
    /// `prefix:command` run from the command line, `prefix` one of its [`PLACE_PREFIXES`] (FAR's `OpenW`
    /// with `OPEN_COMMANDLINE`, `command` the text after the `:`); `folder` the program's folder for
    /// names given without one (FAR's current folder; empty: none). Not a quiet call. Done, what the
    /// program does next is in `*answer`: [`KEY_OPEN`] its panel `path` in the active panel (FAR's
    /// `ProcessPluginPanel`), [`KEY_ACTIVE_FOLDER`], [`KEY_COMMAND_LINE`], [`KEY_SHELL_OPEN`]; none:
    /// nothing.
    pub open_command: unsafe extern "C" fn(
        state: *mut c_void,
        prefix: NcStr,
        command: NcStr,
        folder: NcStr,
        answer: *mut NcKeyAnswer,
    ) -> i32,
    /// The file `path` on a disk, one of its [`PLACE_FILE_MASKS`], offered as `alternative` says
    /// (`OPEN_*`: Enter, Ctrl+PgDn, Shift+F2, Shift+F3; FAR's `AnalyseW`, then `OpenW`); `folder` as for
    /// [`NcPlugin::open_command`]. Not a quiet call. Done, in `*answer`: [`KEY_PASS`] not its file (the
    /// next plugin's, then the program's own, as `AnalyseW` returning FALSE), [`KEY_OPEN`] its panel
    /// `path` over the file's (FAR's `PushPrev`: ".." at its root back to the file), the other places as
    /// for a command; none: done by the plugin itself (FAR's `PANEL_STOP`).
    pub open_file: unsafe extern "C" fn(
        state: *mut c_void,
        path: NcStr,
        alternative: u32,
        folder: NcStr,
        answer: *mut NcKeyAnswer,
    ) -> i32,
    /// Alt+F7's found files and folders (`count` entries at `found`, each named by its absolute path,
    /// with what the search saw of it: size, times, flags; FAR's `SetFindList` gets the search's
    /// `PluginPanelItem`s) for a panel of the plugin's (FAR's `OpenW` with `OPEN_FINDLIST`, then
    /// `SetFindList`). Not a quiet call. Done, in `*answer`: [`KEY_OPEN`] its panel `path` in the active
    /// panel; [`KEY_PASS`] not taken (the next plugin's).
    pub find_list: unsafe extern "C" fn(
        state: *mut c_void,
        found: *const NcEntry,
        count: usize,
        answer: *mut NcKeyAnswer,
    ) -> i32,
    /// What the plugin asked with [`NcHost::synchro`], on its own thread (FAR's `ProcessSynchroEventW`):
    /// not a panel's quiet call, it may do anything a command may (a panel read again).
    pub synchro: unsafe extern "C" fn(state: *mut c_void, param: u64),
    /// The file or folder `path` of the panel `instance`, just put in by a copy or a move (a file once
    /// written, a folder once what went into it is there), given what it keeps of its source: `*times`
    /// (FAR's `PutFiles` items' times and attributes). [`ERROR_UNSUPPORTED`]: the plugin keeps none.
    pub set_times: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        times: *const NcTimes,
    ) -> i32,
    /// The entries `*get` names in the folder `path` of the panel `instance` written out to a disk (FAR's
    /// `GetFilesW`, API 5; a panel that sets [`PANEL_GIVES_FILES`]). Not a panel's quiet call: the plugin
    /// shows its windows (none with [`GET_FIND`] or [`GET_QUICK_VIEW`]). 0 done, [`ERROR_CANCELLED`]
    /// stopped by the user, else why in `last_error`.
    pub get: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        get: *const NcGet,
    ) -> i32,
    /// The `count` entries named at `names` in the folder `path` of the panel `instance` deleted by the
    /// plugin as it does it (FAR's `DeleteFilesW`, API 5; a panel that sets [`PANEL_DELETES`]): the
    /// plugin asks itself, the program shows no question; `mode` `GET_*` as FAR's `OPM_*` (0: F8). Not
    /// a panel's quiet call. 0 done, [`ERROR_CANCELLED`] stopped by the user, else why in `last_error`.
    pub delete_files: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        names: *const NcStr,
        count: usize,
        mode: u32,
    ) -> i32,
    /// A folder made in the folder `path` of the panel `instance` by the plugin as it does it (FAR's
    /// `MakeDirectoryW`, API 5; a panel that sets [`PANEL_MAKES_FOLDERS`]): `*name` comes as the name
    /// asked for (empty: F7, the plugin asks it itself), and goes back as the name made (the plugin's,
    /// valid until its next call), which the cursor goes to. Not a panel's quiet call. 0 done,
    /// [`ERROR_CANCELLED`] stopped by the user, else why in `last_error`.
    pub make_folder: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        mode: u32,
        name: *mut NcStr,
    ) -> i32,
    /// A panel of the plugin's with nothing in it yet, for Shift+F1 (FAR's `OpenFilePlugin` with no
    /// file, `OFP_CREATE`: `AnalyseW` without a name, then `OpenW` with `OPEN_ANALYSE`; API 5): its
    /// instance in `*instance` (the plugin's, valid until its next call), which the program puts the
    /// active panel's files into ([`NcPlugin::put`], its folder `/`) and then closes; empty: the plugin
    /// makes none (the next plugin's). Not a panel's quiet call. 0 done, else why in `last_error`.
    pub open_new: unsafe extern "C" fn(state: *mut c_void, instance: *mut NcStr) -> i32,
    /// The `count` entries named at `names` in the folder `path` of the panel `instance` handed to the
    /// plugin's commands on the file the panel was opened from (FAR's `ProcessHostFileW`, API 5:
    /// Shift+F3, "Archive commands"): the plugin asks what to do itself (arclite's menu "Test archive
    /// files"); `mode` `GET_*` as FAR's `OPM_*` (0: the panel's key). What it did goes in `*done`
    /// ([`HOST_FILE_CHANGED`], [`HOST_FILE_UNSELECT`]; 0: nothing). Not a panel's quiet call. 0 done,
    /// [`ERROR_CANCELLED`] stopped by the user, else why in `last_error`.
    pub process_host_file: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        names: *const NcStr,
        count: usize,
        mode: u32,
        done: *mut u32,
    ) -> i32,
    /// The key `key` (its name as [`NcHost::post_keys`] takes it) just done by the editor, for a plugin
    /// with a [`PLACE_EDITOR_KEYS`] item (FAR's `ProcessEditorInputW`, which here comes after the
    /// editor's own handling, as AutoWrap's `ECTL_PROCESSINPUT` makes it; API 10): it may change the
    /// editor through [`NcHost::editor`]; the keys typed after it wait for its end.
    pub editor_key: unsafe extern "C" fn(state: *mut c_void, key: NcStr) -> i32,
    /// The language chosen changed (Options > Languages; FAR's `ReloadLanguage`, API 12): the plugin
    /// reads its texts again ([`NcHost::texts`]); the program asks its items again as its menus open.
    pub language: unsafe extern "C" fn(state: *mut c_void),
    /// The transfer settings of a copy out of or into the panel `instance` the program copies
    /// ([`PANEL_PROGRAM_COPIES`], API 16, ADR-0037), into `*settings`: `flags` [`TRANSFER_UPLOAD`] into
    /// the panel, [`TRANSFER_MOVE`] moved; without [`TRANSFER_ASK`] the plugin's defaults (a quiet call,
    /// no window), with it the plugin's dialog over the settings given and the user's choice written
    /// back. 0 done, [`ERROR_CANCELLED`] Esc, [`ERROR_UNSUPPORTED`] it has none (the program's
    /// [`NcTransferSettings::DEFAULT`]), else why in `last_error`.
    pub transfer_settings: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        flags: u32,
        settings: *mut NcTransferSettings,
    ) -> i32,
    /// The sum of the file `path` of the panel `instance` as the server counts it (API 16, ADR-0037:
    /// "Verify the copies" without reading the copy back): `algorithms` the names the program can count
    /// too, best first, separated by commas, as the program names them (`SHA-256,SHA-512,SHA-384,SHA-224`);
    /// the one used in `*algorithm` by the same name, the sum in
    /// hexadecimal in `*sum` (the plugin's, valid until its next call). [`ERROR_UNSUPPORTED`]: none of
    /// them (the program reads the copy back).
    pub checksum: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        algorithms: NcStr,
        algorithm: *mut NcStr,
        sum: *mut NcStr,
    ) -> i32,
    /// The disk's file `path` (one of the plugin's [`PLACE_VIEW_MASKS`](crate::PLACE_VIEW_MASKS)) as the
    /// plugin shows it in the quick view's area: `width` * `height` cells at `cells` (the host's, all
    /// blank), row by row (API 17, ADR-0038 §5). A quiet call, never a window, returned at once:
    /// [`VIEW_DRAWN`](crate::VIEW_DRAWN), [`VIEW_DRAWN_MORE`](crate::VIEW_DRAWN_MORE) (drawn, and asked
    /// again at the program's next tick), [`VIEW_NOT_READY`](crate::VIEW_NOT_READY) (asked again at the
    /// program's next tick), [`VIEW_PASS`](crate::VIEW_PASS) (the program's quick view); else why in
    /// `last_error`. `pixels` (API 20): the terminal's real pixels the picture may be put in, null when
    /// it draws none.
    pub view: unsafe extern "C" fn(
        state: *mut c_void,
        path: NcStr,
        width: u32,
        height: u32,
        cells: *mut NcCell,
        pixels: *mut NcViewPixels,
    ) -> i32,
    /// The file `path` is about to be written anew into the panel `instance` by a copy (API 23): `*coming`
    /// tells its size and date, before the `WRITE_NEW` of it. Not a must: a file of no known copy comes
    /// without it. A failure is the copy's, nothing written.
    pub coming: unsafe extern "C" fn(
        state: *mut c_void,
        instance: NcStr,
        path: NcStr,
        coming: *const NcComing,
    ) -> i32,
}

/// [`NcPlugin::write`]'s modes.
pub const WRITE_NEW: u32 = 0;
/// Its data added at the file's end; with no `WRITE_NEW` before it in the copy (API 16, ADR-0037: a
/// `.filepart` resumed) at the end of the file the panel already has.
pub const WRITE_APPEND: u32 = 1;
/// No more is written to it: it is whole (API 9).
pub const WRITE_END: u32 = 2;
/// No more is written to it: its copy failed or stopped (API 9).
pub const WRITE_ABORT: u32 = 3;

/// [`NcPlugin::remove`]'s kinds.
pub const REMOVE_FILE: u32 = 0;
pub const REMOVE_FOLDER: u32 = 1;

/// A panel's call failed ([`NcPlugin::list`] and the like; 0: done), as the program's errors tell apart.
pub const ERROR_OTHER: i32 = 1;
pub const ERROR_NOT_FOUND: i32 = 2;
pub const ERROR_DENIED: i32 = 3;
pub const ERROR_EXISTS: i32 = 4;
pub const ERROR_UNSUPPORTED: i32 = 5;
/// The user stopped it (Esc at the plugin's question): nothing done.
pub const ERROR_CANCELLED: i32 = 6;
