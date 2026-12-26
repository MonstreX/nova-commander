//! What the host gives a plugin ([`NcHost`]): its version, its folder and the functions the plugin may
//! call, with the flags and codes of those functions.

use core::ffi::c_void;

use crate::*;

/// What the host gives a plugin: its version, its folder and the functions the plugin may call.
#[repr(C)]
pub struct NcHost {
    pub api_version: u32,
    /// `size_of::<NcHost>()` of the host that made it.
    pub size: usize,
    /// [`ABI`] of the host's build.
    pub abi: u64,
    /// The host's own, handed back with every call.
    pub context: *mut c_void,
    /// The plugin's folder (`plugins\<name>`), valid while it is loaded: its own files are there.
    pub folder: NcStr,
    /// A message window (FAR's `Message`, always as with `FMSG_ALLINONE`): `text`'s lines and `buttons`'
    /// labels, joined by `\n` (an empty last line kept, unlike FAR's), `&` before a hotkey letter. A line
    /// starting with `\u{1}` is a separator, with `\u{2}` a double one, the rest of it a title in its
    /// middle; a line too long for
    /// the screen is a read-only line that scrolls. Blocks until the user closes it: the index of the button
    /// pressed, -1 for Esc. With no buttons the window stays while the plugin works (until its call ends or
    /// its next window) and the call returns 0 at once. -1 at once while the plugin starts (no window then).
    /// `flags`: [`MESSAGE_WARNING`], [`MESSAGE_LEFT_ALIGN`], [`MESSAGE_ERROR`], one of the button sets
    /// `MESSAGE_BUTTONS_*` (then `buttons` is not read).
    ///
    /// Safety (every host function): `context` is the table's own; called on the plugin's thread; what the
    /// pointers give lives through the call.
    pub message: unsafe extern "C" fn(
        context: *mut c_void,
        flags: u32,
        title: NcStr,
        text: NcStr,
        buttons: NcStr,
    ) -> i32,
    /// A menu (FAR's `Menu`): blocks until the user closes it. Returns the item under the cursor when it
    /// closed (-1 for Esc or no item); `key` (when not null) gets the index of the break key that closed it,
    /// -1 when Enter or Esc did.
    pub menu: unsafe extern "C" fn(context: *mut c_void, menu: *const NcMenu, key: *mut i32) -> i32,
    /// An input line (FAR's `InputBox`): `prompt` above `initial`'s text, `history` the line's history
    /// (empty: none; FAR's `HistoryName`). `flags`: `INPUT_*` (FAR's `FIB_*` of the same values). Blocks
    /// until the user closes it: 0 with the text in `text` (the host's, valid until the plugin's next call
    /// to the host), -1 for Esc - and for an empty text without [`INPUT_ENABLE_EMPTY`].
    pub input: unsafe extern "C" fn(
        context: *mut c_void,
        title: NcStr,
        prompt: NcStr,
        initial: NcStr,
        history: NcStr,
        flags: u32,
        text: *mut NcStr,
    ) -> i32,
    /// A line in the plugin's log (`settings\Logs\<plugin>.log`): what a plugin would print goes here, as
    /// its stdout is the program's screen.
    pub log: unsafe extern "C" fn(context: *mut c_void, text: NcStr),
    /// A dialog (FAR's `DialogInit` / `DialogRun`): blocks until it closes. Returns the index of the button
    /// item that closed it, -1 for Esc (or the dialog gone another way, or asked while the plugin starts).
    /// Every item's last value is written to `values` (up to `count` of them; texts the host's, valid until
    /// the plugin's next call to the host). Its handler is called on the plugin's thread meanwhile.
    pub dialog: unsafe extern "C" fn(
        context: *mut c_void,
        dialog: *const NcDialog,
        values: *mut NcDialogValue,
        count: usize,
    ) -> i32,
    /// A change of a dialog's item asked from its handler, with the `handle` the handler was given (valid
    /// during that call only). 0: taken, -1: no such item or handle.
    pub dialog_change: unsafe extern "C" fn(
        context: *mut c_void,
        handle: *mut c_void,
        change: *const NcDialogChange,
    ) -> i32,
    /// The plugin's value of `key` (FAR's `PluginSettings::Get`; values are text, kept by the program in its
    /// settings as `plugins.<name>.settings.<key>`): 0 with the text in `value` (the host's, valid until
    /// the plugin's next call to the host), -1 when there is none.
    pub setting: unsafe extern "C" fn(context: *mut c_void, key: NcStr, value: *mut NcStr) -> i32,
    /// The plugin's value of `key` set to `value` (FAR's `PluginSettings::Set`): read back at once, saved
    /// with the program's settings.
    pub set_setting: unsafe extern "C" fn(context: *mut c_void, key: NcStr, value: NcStr),
    /// `len` bytes at `bytes` in the code page `code_page` ([`CODE_PAGE_ANSI`], [`CODE_PAGE_OEM`] or the
    /// page's number) as text in `text` (the host's, valid until the plugin's next call to the host;
    /// FAR's `MultiByteToWideChar`, what a plugin cannot read in Rust): 0, -1 for a page the system has
    /// not.
    pub decode: unsafe extern "C" fn(
        context: *mut c_void,
        code_page: u32,
        bytes: *const u8,
        len: usize,
        text: *mut NcStr,
    ) -> i32,
    /// How far the call running is (ADR-0019 §5): `done` of `total` (0: not known) and `text` (the item at
    /// hand). The program's window over a call that lasts shows it; never blocks.
    pub progress: unsafe extern "C" fn(context: *mut c_void, done: u64, total: u64, text: NcStr),
    /// Whether the user asked the call running to stop (FAR's `CheckForEsc`, without blocking): 1 yes,
    /// 0 no. A call that sees it ends at once with what it did, its usual answer (for a list: what was
    /// read; for a key: what to do with what was done). One that does not is let go after a while: its
    /// late answer is let be.
    pub cancelled: unsafe extern "C" fn(context: *mut c_void) -> i32,
    /// The panel `which` (`WHICH_*`) as it is now, into `state`: 0, -1 when the program is not
    /// listening (the plugin starting) or from another thread. In a panel's call (its folder listed, a
    /// file, a title) as the program last saw it; the program may be waiting for that call, so
    /// `panel_items` and `panel_do` answer -1 there.
    pub panel_state:
        unsafe extern "C" fn(context: *mut c_void, which: u32, state: *mut NcPanelState) -> i32,
    /// The panel's items from `from`, as many as `count` into `items` (`flags`: [`ITEMS_SELECTED`]):
    /// how many there are in all (from 0), -1 as for `panel_state`.
    pub panel_items: unsafe extern "C" fn(
        context: *mut c_void,
        which: u32,
        flags: u32,
        from: usize,
        items: *mut NcPanelItem,
        count: usize,
    ) -> isize,
    /// `action` done to the panel `which` (the command line, the viewer and the editor are no panel's:
    /// `which` is not read): 0, -1 when it could not be; a text answered in `answer` (when not null).
    pub panel_do: unsafe extern "C" fn(
        context: *mut c_void,
        which: u32,
        action: *const NcPanelAction,
        answer: *mut NcStr,
    ) -> i32,
    /// The plugin's [`NcPlugin::synchro`] called with `param` on its own thread once that thread is free
    /// (FAR's `ACTL_SYNCHRO`): any thread of the plugin's may ask (a worker that saw a change); never
    /// blocks. Asked again before it came, it comes once for each.
    pub synchro: unsafe extern "C" fn(context: *mut c_void, param: u64),
    /// The keys named in `keys` (separated by spaces: "Shift+F6", "Ctrl+R") done by the program as if
    /// typed, once the plugin's call has returned (FAR's `ACTL_POSTKEYSEQUENCE`, a macro's `Keys` posted):
    /// 0, -1 when a name is not a key (nothing done) or as for `panel_state`.
    pub post_keys: unsafe extern "C" fn(context: *mut c_void, keys: NcStr) -> i32,
    /// The program's screen into `screen` (FAR's `ACTL_GETFARRECT`, `ACTL_GETFARHWND`): 0, -1 as for
    /// `panel_state`.
    pub screen: unsafe extern "C" fn(context: *mut c_void, screen: *mut NcScreen) -> i32,
    /// Whether each of `count` entries at `entries` passes the filter of the panel `which` (Ctrl+I; FAR's
    /// `FileFilterControl` with `FFT_PANEL` and `FFCTL_ISFILEINFILTER`): `results[i]` 1 or 0, every one 1
    /// without a filter. 0, -1 as for `panel_state`.
    pub filter: unsafe extern "C" fn(
        context: *mut c_void,
        which: u32,
        entries: *const NcEntry,
        count: usize,
        results: *mut u8,
    ) -> i32,
    /// `text` put on the clipboard (FAR's `CopyToClipboard`): 0, -1 as for `panel_state`.
    pub clipboard: unsafe extern "C" fn(context: *mut c_void, text: NcStr) -> i32,
    /// The plugin's help (its folder's `.hlf` in the help's language) at `topic` shown over everything,
    /// the call returning once the user closes it (FAR's modal `ShowHelp` with its module): `:Topic` the
    /// program's, `<folder\>Topic` another file's, an empty one the file's contents. 0 the topic was
    /// shown, -1 not (no help file or no such topic, told to the user) or as for `panel_state`.
    pub show_help: unsafe extern "C" fn(context: *mut c_void, topic: NcStr) -> i32,
    /// A plugin found, loaded or unloaded while the program runs (FAR's `PluginsControl`, farcmds'
    /// `load:` / `unload:`): `action` `PLUGINS_*`, `text` a plugin's name (looked for first) or an
    /// absolute path of its folder, its manifest or its library. 0 done (a load: started, its failure shown by the program), -1 not (no
    /// such plugin, a name loaded already) or as for `panel_state`. A plugin unloading itself is let go
    /// as its call ends.
    pub plugins_control:
        unsafe extern "C" fn(context: *mut c_void, action: u32, text: NcStr) -> i32,
    /// Whether the program asks before the work `name` (its Confirmations; FAR's `FSSF_CONFIRMATIONS`
    /// by FAR's names: `Delete`, `DeleteFolder`, `RO`, `Drag`, `Esc`, `Exit`, `HistoryClear`,
    /// `RemoveConnection`, whatever their case): 1 it asks, 0 it does not, -1 a name this build does not
    /// know or as for `panel_state`.
    pub confirmation: unsafe extern "C" fn(context: *mut c_void, name: NcStr) -> i32,
    /// Whether the file name `name` (no folder) matches `masks` in the program's masks (FAR's
    /// `ProcessName` with `PN_CMPNAMELIST`: `*.zip,*.rar`, `|` before the exclusions, `<group>`, regular
    /// expressions): 1 it does, 0 it does not, -1 masks with errors or as for `panel_state` (API 5).
    pub match_masks: unsafe extern "C" fn(context: *mut c_void, masks: NcStr, name: NcStr) -> i32,
    /// The stop the user asked of the call running forgotten: `cancelled` answers 0 again until the next
    /// Esc (arclite's "Do you want to interrupt current operation?" answered No; API 5).
    pub resume: unsafe extern "C" fn(context: *mut c_void),
    /// The plugin's data folder beside the program's settings (`settings\Plugins\<name>`; API 7), valid
    /// while it is loaded: what the user's work with it keeps (NetWay's sessions), never in `folder`, which
    /// an update of the plugin replaces. Not made by the host: the plugin makes it when it writes there.
    pub data_folder: NcStr,
    /// The `count` entries `names` of the folder `folder` of the plugin's panel `instance` copied (moved
    /// with [`TRANSFER_MOVE`]) into the disk's folder `disk`, or with [`TRANSFER_UPLOAD`] the disk's
    /// entries `names` of `disk` into `folder`, as one of the program's own background tasks (its
    /// progress dialog, its questions, F12's list): the task reads and writes through the plugin's file
    /// calls ([`NcPlugin::read`], [`NcPlugin::write`], ...). Asked from the plugin's thread (NetBox's
    /// "Transfer on background"); 0 when the task is started, -1 when not (API 9).
    pub transfer: unsafe extern "C" fn(
        context: *mut c_void,
        instance: NcStr,
        folder: NcStr,
        names: *const NcStr,
        count: usize,
        disk: NcStr,
        flags: u32,
    ) -> i32,
    /// `action` done to the editor up (FAR's `EditorControl`, API 10), asked from a call of the
    /// plugin's made while it is up (its [`PLACE_EDITOR`] item); the answer in `answer` (when not
    /// null): 0, -1 when it could not be (no editor, a line not there, lock mode for an edit) or as for
    /// `panel_state`.
    pub editor: unsafe extern "C" fn(
        context: *mut c_void,
        action: *const NcEditorAction,
        answer: *mut NcEditorAnswer,
    ) -> i32,
    /// The plugin's texts in the language chosen (FAR's `GetMsg`, API 12): the host reads the plugin's
    /// language files in its `folder` (FAR's format, `.Language=Name,Description` naming the language,
    /// the texts by key; the user's `<file>.custom` over them) and answers the language's name in
    /// `language` and `*count` texts at `*texts` (the host's, valid until the plugin's next call to the
    /// host); none: the plugin's own English is shown. 0, -1 from another thread.
    pub texts: unsafe extern "C" fn(
        context: *mut c_void,
        language: *mut NcStr,
        texts: *mut *const NcText,
        count: *mut usize,
    ) -> i32,
    /// The clipboard's text (FAR's `PasteFromClipboard`, API 15) in `text` (the host's, valid until the
    /// plugin's next call to the host; empty when it holds none): 0, -1 when it could not be read or
    /// from another thread.
    pub paste: unsafe extern "C" fn(context: *mut c_void, text: *mut NcStr) -> i32,
    /// `text` in the code page `code_page` (FAR's `WideCharToMultiByte`, API 15; the pages as
    /// `decode`'s), what it cannot hold its default character: `*len` bytes at `*bytes` (the host's,
    /// valid until the plugin's next call to the host). 0, -1 for a page the system has not, a text
    /// over the host's most (64 MiB, as `decode`'s) or from another thread.
    pub encode: unsafe extern "C" fn(
        context: *mut c_void,
        code_page: u32,
        text: NcStr,
        bytes: *mut *const u8,
        len: *mut usize,
    ) -> i32,
    /// The plugin's own full-screen window (API 17, ADR-0038): shown until its handler closes it or the
    /// program does, the plugin's thread waiting in the call while the handler hears its events (as a
    /// dialog's). 0 closed, -1 not shown (asked while the plugin starts, from another thread, the
    /// window unreadable).
    pub window: unsafe extern "C" fn(context: *mut c_void, window: *const NcWindow) -> i32,
    /// The plugin's colour roles (API 17, ADR-0038 §3): `count` of them at `roles`, each a theme's name
    /// and its default; a cell's `COLOR_ROLE | n` is role `n` of the last call, as the theme gives it
    /// or else its default. 0, -1 from another thread.
    pub colors:
        unsafe extern "C" fn(context: *mut c_void, roles: *const NcColorRole, count: usize) -> i32,
    /// The program's viewer or editor (`how`: [`OPEN_FILE_VIEW`], [`OPEN_FILE_EDIT`], maybe with
    /// [`OPEN_FILE_CODE_PAGE`]) on the disk's file `path` (API 17; FAR's `Viewer` / `Editor`, modal), shown
    /// over what is in front, the plugin's thread waiting until it closes; `title` its name (empty: the
    /// file's). The answer in `*answer` when not null ([`OPEN_FILE_SAVED`]). 0, -1 not opened or from
    /// another thread.
    pub open_file: unsafe extern "C" fn(
        context: *mut c_void,
        path: NcStr,
        title: NcStr,
        how: u32,
        code_page: u32,
        answer: *mut u32,
    ) -> i32,
    /// A picture put on the clipboard as a picture, not a file (API 21, U10b): `width` x `height`
    /// pixels of red, green, blue and alpha at `rgba` (`width * height * 4` bytes) and the same picture
    /// in PNG, `png_len` bytes at `png` (what a desktop's clipboard and the chats read). 0, -1 when it
    /// could not be put, the pixels are not the size's or from another thread.
    pub clipboard_picture: unsafe extern "C" fn(
        context: *mut c_void,
        width: u32,
        height: u32,
        rgba: *const u8,
        png: *const u8,
        png_len: usize,
    ) -> i32,
    /// The file `name` of the folder the panel `which` shows as a file on a disk (API 22, U13a: a
    /// picture of an archive), asked from the plugin's own window ([`NcHost::window`]) while it is up.
    /// Never blocks: [`PANEL_FILE_READY`] with its path in `path` (the host's, valid until the
    /// plugin's next call to the host), [`PANEL_FILE_COPYING`] while the program copies it out of the
    /// panel's plugin (started by the first call; ask again at a tick), -1 when there is no such file,
    /// it could not be copied or no window of the plugin's is up. The program's copies go with the
    /// window, and the ones asked for longest ago past the last sixteen: a copy gone is asked for anew.
    pub panel_file: unsafe extern "C" fn(
        context: *mut c_void,
        which: u32,
        name: NcStr,
        path: *mut NcStr,
    ) -> i32,
    /// The name `name` takes by the mask `mask` (FAR's `ProcessName` with `PN_GENERATENAME`, its
    /// `ConvertWildcards`, API 24, U18j): `*.old` makes `report` `report.old`, as the program's copy to
    /// a mask does; the mask's folder comes before the name made, else `name`'s own folder; a mask whose
    /// name has no `*` or `?` is given back as it is. With `part` above 0 only `name`'s first `part` bytes are made by the mask and the
    /// rest kept after them (FAR's size in the flags); a `part` past the name or inside a character is
    /// the whole name. The name made in `made` (the host's, valid until the plugin's next call to the
    /// host; empty when the mask leaves nothing). 0, -1 from another thread.
    pub generate_name: unsafe extern "C" fn(
        context: *mut c_void,
        name: NcStr,
        mask: NcStr,
        part: usize,
        made: *mut NcStr,
    ) -> i32,
}

/// [`NcHost::panel_file`]'s answers: the file's path given.
pub const PANEL_FILE_READY: i32 = 0;
/// Being copied.
pub const PANEL_FILE_COPYING: i32 = 1;

/// [`NcHost::transfer`]'s flags: from the disk into the panel.
pub const TRANSFER_UPLOAD: u32 = 1;
/// Moved: the sources removed once copied.
pub const TRANSFER_MOVE: u32 = 2;
/// [`NcPlugin::transfer_settings`]'s flags beside the two above: the plugin's dialog over the
/// settings given (API 16); without it, its defaults written with no window.
pub const TRANSFER_ASK: u32 = 4;

/// [`NcHost::plugins_control`]'s actions: whether the plugin is loaded (FAR's `PCTL_FINDPLUGIN`).
pub const PLUGINS_FIND: u32 = 0;
/// The plugin loaded (`PCTL_LOADPLUGIN`).
pub const PLUGINS_LOAD: u32 = 1;
/// The plugin unloaded (`PCTL_UNLOADPLUGIN`).
pub const PLUGINS_UNLOAD: u32 = 2;

/// [`NcHost::decode`]'s page of the system's ANSI code (Windows' `CP_ACP`).
pub const CODE_PAGE_ANSI: u32 = 0;
/// The system's OEM code page, the console's (Windows' `CP_OEMCP`).
pub const CODE_PAGE_OEM: u32 = 1;
