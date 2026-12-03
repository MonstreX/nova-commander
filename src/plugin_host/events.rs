//! What a plugin asks of the program, or what happened to its call: the events the program hears from
//! the plugins' threads.

use std::sync::mpsc::Sender;

use super::windows::{self, Answer, MessageRequest, Request};
use super::{PluginItems, disk_files, editor_requests, ffi, panel_requests, plugin_window};
use crate::vfs::VfsPath;

/// What a plugin asks of the program, or what happened to its call.
#[derive(Debug)]
pub enum Event {
    /// A window; the plugin waits for `reply` (a window gone without one: Esc).
    Ask {
        plugin: String,
        request: Request,
        reply: Sender<Answer>,
    },
    /// A dialog; the plugin's thread waits in it, hearing the program through `talk` (the dialog gone
    /// without its end: Esc).
    Dialog {
        plugin: String,
        request: windows::DialogRequest,
        talk: Sender<windows::DialogMessage>,
    },
    /// A message without buttons, kept while the plugin works on.
    Busy {
        plugin: String,
        message: MessageRequest,
        /// The call that showed it (Esc asks that one to stop).
        call: u64,
    },
    /// The call that showed a [`Event::Busy`] window has ended: the window goes.
    Done { plugin: String },
    /// A command failed: the plugin's reason; `serial` the program's number for a command, drive menu
    /// item or configuration it ends.
    Failed {
        plugin: String,
        error: String,
        serial: Option<u64>,
    },
    /// The command or drive menu item `serial` ended without opening a panel (ADR-0019: its wait ends).
    Ran { plugin: String, serial: u64 },
    /// A command or a drive menu item opened the plugin's panel `path` (at its root) for the panel
    /// `target` the item was run for.
    Panel {
        plugin: String,
        target: usize,
        path: VfsPath,
        serial: u64,
    },
    /// A key of the plugin's panel's own was handled for the panel `side` (0 the left): what the program
    /// does next; `serial` the program's number for the press, the keys after it held until then.
    Key {
        plugin: String,
        side: usize,
        /// The program's number for the press it answers.
        serial: u64,
        answer: ffi::KeyAnswer,
    },
    /// A put into the plugin's panel ended (`done`: the paths taken; false: the user stopped it); the
    /// panels showing it are read again.
    Put { plugin: String, done: bool },
    /// Files written out by the plugin for the press `serial` ended: `Ok(true)` done, `Ok(false)` stopped
    /// by the user, `Err` the plugin's reason (FAR's `GetFilesW` returning 1, -1, 0).
    Got {
        plugin: String,
        serial: u64,
        result: Result<bool, String>,
    },
    /// A folder made by the plugin for the press `serial` (FAR's `MakeDirectoryW` returned): its name,
    /// none when the user stopped it, else the plugin's reason.
    Made {
        plugin: String,
        serial: u64,
        result: Result<Option<String>, String>,
    },
    /// A panel's entries handed to the plugin's commands on its file for the press `serial` (FAR's
    /// `ProcessHostFileW` returned): what it did (`HOST_FILE_*` bits; 0 also when the user stopped it),
    /// else the plugin's reason.
    Processed {
        plugin: String,
        serial: u64,
        result: Result<u32, String>,
    },
    /// A disk's file offered for Shift+F2 / Shift+F3 for the press `serial` ended (`disk_files`): how,
    /// and the plugin's reason when it failed.
    DiskFile {
        plugin: String,
        serial: u64,
        end: disk_files::DiskEnd,
        error: Option<String>,
    },
    /// Shift+F1's files put into a new panel of the plugin's for the press `serial` (FAR's
    /// `PluginPutFilesToNew`): `done` false when the user stopped it.
    Created {
        plugin: String,
        serial: u64,
        done: bool,
    },
    /// The plugin set its value of `key` (FAR's `PluginSettings::Set`): the program keeps it in its
    /// settings as `plugins.<name>.settings.<key>`.
    Setting {
        plugin: String,
        key: String,
        value: String,
    },
    /// The plugin asks for its `synchro` with `param` on its thread (FAR's `ACTL_SYNCHRO`), from any of
    /// its threads.
    Synchro { plugin: String, param: u64 },
    /// The plugin asks of a panel (API 3, FAR's `PanelControl`); its thread waits for `reply` (none sent:
    /// it fails). Never asked in a panel's call: that one reads [`PluginHost::panels_seen`].
    PanelAsk {
        plugin: String,
        request: panel_requests::PanelRequest,
        reply: Sender<panel_requests::PanelAnswer>,
    },
    /// A request to the editor up (API 10, FAR's `EditorControl`); the plugin waits for `reply`.
    EditorAsk {
        plugin: String,
        request: editor_requests::EditorRequest,
        reply: Sender<editor_requests::EditorAnswer>,
    },
    /// A copy's transfer settings asked of the plugin for the press `serial` (API 16, ADR-0037): its
    /// defaults or its dialog's choice, none for Esc, else its reason.
    Settled {
        plugin: String,
        serial: u64,
        result: Result<Option<crate::vfs::transfer_settings::TransferSettings>, String>,
    },
    /// The plugin's own window (API 17, ADR-0038); its thread waits in it, hearing the program through
    /// `talk` (the window gone without [`plugin_window::WindowMessage::Close`]: closed too).
    Window {
        plugin: String,
        request: plugin_window::WindowRequest,
        talk: Sender<plugin_window::WindowMessage>,
    },
    /// The plugin's colour roles: each a name and its default (`"yellow on blue"`).
    Colors {
        plugin: String,
        roles: Vec<(String, String)>,
    },
    /// The program's viewer or editor on a file; the plugin waits for `reply`, sent as it closes.
    OpenFile {
        plugin: String,
        request: plugin_window::OpenFileRequest,
        reply: Sender<plugin_window::OpenFileEnd>,
    },
    /// A configuration of the plugin ended (FAR's `ConfigureW`): `Ok` with its items read again when it
    /// said the settings changed (the plugins' panels shown are read again too, FAR's
    /// `ConfigureCurrent`), none when they did not; `Err` the configuration's own failure.
    Configured {
        plugin: String,
        result: Result<Option<PluginItems>, String>,
        serial: u64,
    },
}
