//! What a plugin writes out of its panel and takes into it (FAR's `GetFilesInfo` and `PutFilesInfo`, API 5):
//! the requests of [`NcPlugin::get`](crate::NcPlugin::get) and [`NcPlugin::put`](crate::NcPlugin::put).

use crate::NcStr;

/// What [`NcPlugin::get`](crate::NcPlugin::get) writes out and where (FAR's `GetFilesInfo`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcGet {
    /// `count` names of entries of the panel's folder.
    pub names: *const NcStr,
    pub count: usize,
    /// The folder on a disk they go to (FAR's `DestPath`; the plugin's dialog may change it).
    pub destination: NcStr,
    /// Non-zero: moved (F6), the plugin removing what it wrote out.
    pub moving: u32,
    /// `GET_*`; 0: F5 / F6, the plugin's dialog first.
    pub mode: u32,
    /// The program's folder for names given without one (FAR's current folder); empty: none.
    pub folder: NcStr,
}

/// What [`NcPlugin::put`](crate::NcPlugin::put) takes in (FAR's `PutFilesInfo`, API 5).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcPut {
    /// `count` files and folders on a disk by their absolute paths.
    pub sources: *const NcStr,
    pub count: usize,
    /// Non-zero: moved (F6), the plugin removing the sources it took.
    pub moving: u32,
    /// `GET_*` (FAR's `OPM_*`): [`GET_EDIT`](crate::GET_EDIT) the editor's copy put back after F4; 0:
    /// F5 / F6.
    pub mode: u32,
    /// The folder the sources were taken from (FAR's `SrcPath`); empty: none.
    pub folder: NcStr,
}

/// A copy's transfer settings of a panel the program copies ([`PANEL_PROGRAM_COPIES`](crate::PANEL_PROGRAM_COPIES),
/// API 16, ADR-0037; WinSCP's `TCopyParamType` as far as a copy uses it): kept and shown by the plugin
/// ([`NcPlugin::transfer_settings`](crate::NcPlugin::transfer_settings)), applied by the program's
/// engine. Texts written by the plugin are its own, valid until its next call.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcTransferSettings {
    /// `SETTINGS_*`.
    pub flags: u32,
    /// `CASE_*`: the case of the names written.
    pub name_case: u32,
    /// `TEXT_*`: which files go as text (their lines' ends changed).
    pub text: u32,
    /// [`TEXT_MASKS`]' files, in the program's masks.
    pub text_masks: NcStr,
    /// With [`SETTINGS_SET_RIGHTS`]: the Unix rights an upload's files get (the low 12 bits).
    pub rights: u32,
    /// Bytes a second; 0: no limit.
    pub speed_limit: u64,
    /// `RESUME_*`: which files go under `<name>.filepart` first.
    pub resume: u32,
    /// [`RESUME_FROM`]'s size in bytes.
    pub resume_threshold: u64,
    /// The plugin's line of them for the copy dialog (NetBox's `GetInfoStr`).
    pub summary: NcStr,
}

impl NcTransferSettings {
    /// What a copy keeps when nobody says otherwise: names as they are, binary, times kept, no limit.
    pub const DEFAULT: Self = Self {
        flags: SETTINGS_KEEP_TIME,
        name_case: CASE_KEEP,
        text: TEXT_OFF,
        text_masks: NcStr::EMPTY,
        rights: 0,
        speed_limit: 0,
        resume: RESUME_OFF,
        resume_threshold: 0,
        summary: NcStr::EMPTY,
    };
}

/// [`NcTransferSettings::flags`]: the copy keeps its source's modification time.
pub const SETTINGS_KEEP_TIME: u32 = 1;
/// A download's characters a disk refuses written as `%XX`, an upload's `%XX` read back.
pub const SETTINGS_REPLACE_INVALID: u32 = 2;
/// An upload's files and folders get [`NcTransferSettings::rights`].
pub const SETTINGS_SET_RIGHTS: u32 = 4;
/// With [`SETTINGS_SET_RIGHTS`]: a folder gets X where it has R.
pub const SETTINGS_ADD_X: u32 = 8;
/// Rights or times the server refuses are let be (the copy is not failed for them).
pub const SETTINGS_IGNORE_RIGHTS_ERRORS: u32 = 16;
/// A download of a file its owner cannot write comes read-only.
pub const SETTINGS_KEEP_READ_ONLY: u32 = 32;
/// An upload's source loses its Archive attribute.
pub const SETTINGS_CLEAR_ARCHIVE: u32 = 64;

/// [`NcTransferSettings::name_case`]: names as they are.
pub const CASE_KEEP: u32 = 0;
pub const CASE_UPPER: u32 = 1;
pub const CASE_LOWER: u32 = 2;
/// The first letter upper, the rest lower.
pub const CASE_FIRST_UPPER: u32 = 3;
/// An upper-case 8.3 name lowered, the others as they are.
pub const CASE_LOWER_SHORT: u32 = 4;

/// [`NcTransferSettings::text`]: every file binary.
pub const TEXT_OFF: u32 = 0;
/// Every file as text.
pub const TEXT_ALL: u32 = 1;
/// The files of [`NcTransferSettings::text_masks`] as text.
pub const TEXT_MASKS: u32 = 2;

/// [`NcTransferSettings::resume`]: no file under `.filepart`.
pub const RESUME_OFF: u32 = 0;
/// Every file.
pub const RESUME_ON: u32 = 1;
/// The files of [`NcTransferSettings::resume_threshold`] bytes or more.
pub const RESUME_FROM: u32 = 2;
