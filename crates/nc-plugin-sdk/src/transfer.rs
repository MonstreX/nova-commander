//! A copy's transfer settings of a panel the program copies (API 16, ADR-0037;
//! [`PanelFlags::program_copies`](crate::PanelFlags)): the plugin keeps them and shows its dialog of
//! them ([`Plugin::transfer_settings`]), the program's engine applies them; the server's sum of a file
//! for "Verify the copies" ([`Plugin::checksum`]).

use std::ffi::c_void;

use crate::api::{
    CASE_FIRST_UPPER, CASE_KEEP, CASE_LOWER, CASE_LOWER_SHORT, CASE_UPPER, NcStr,
    NcTransferSettings, RESUME_FROM, RESUME_OFF, RESUME_ON, SETTINGS_ADD_X, SETTINGS_CLEAR_ARCHIVE,
    SETTINGS_IGNORE_RIGHTS_ERRORS, SETTINGS_KEEP_READ_ONLY, SETTINGS_KEEP_TIME,
    SETTINGS_REPLACE_INVALID, SETTINGS_SET_RIGHTS, TEXT_ALL, TEXT_MASKS, TEXT_OFF, TRANSFER_ASK,
    TRANSFER_MOVE, TRANSFER_UPLOAD,
};
use crate::files::{code, refuse};
use crate::panel::host_text;
use crate::{Kept, Plugin, state};

/// The case of the names a copy writes (WinSCP's `TFileNameCase`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NameCase {
    #[default]
    Keep,
    Upper,
    Lower,
    FirstUpper,
    /// An upper-case 8.3 name lowered, the others as they are.
    LowerShort,
}

/// Which files go as text, their lines' ends changed (WinSCP's `TTransferMode`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TextMode {
    #[default]
    Off,
    All,
    /// The files of these masks (the program's masks).
    Masks(String),
}

/// Which files go under `<name>.filepart` first (WinSCP's `TResumeSupport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Resume {
    #[default]
    Off,
    On,
    /// The files of this many bytes or more.
    From(u64),
}

/// A copy's transfer settings (the ABI's `NcTransferSettings`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferSettings {
    /// The copy keeps its source's modification time.
    pub keep_time: bool,
    /// A download's characters a disk refuses written as `%XX`, an upload's `%XX` read back.
    pub replace_invalid: bool,
    /// The Unix rights an upload's files get; `None`: the server's.
    pub rights: Option<u16>,
    /// With `rights`: a folder gets X where it has R.
    pub add_x: bool,
    /// Rights or times the server refuses are let be.
    pub ignore_rights_errors: bool,
    /// A download of a file its owner cannot write comes read-only.
    pub keep_read_only: bool,
    /// An upload's source loses its Archive attribute.
    pub clear_archive: bool,
    pub name_case: NameCase,
    pub text: TextMode,
    /// Bytes a second; 0: no limit.
    pub speed_limit: u64,
    pub resume: Resume,
    /// Its line for the copy dialog (NetBox's `GetInfoStr`).
    pub summary: String,
}

impl Default for TransferSettings {
    /// The ABI's `NcTransferSettings::DEFAULT`: names as they are, binary, times kept, no limit.
    fn default() -> Self {
        Self::of(&NcTransferSettings::DEFAULT)
    }
}

impl TransferSettings {
    /// The host's settings as the plugin reads them (its texts copied).
    pub(crate) fn of(raw: &NcTransferSettings) -> Self {
        let flag = |flag: u32| raw.flags & flag != 0;
        let name_case = match raw.name_case {
            CASE_UPPER => NameCase::Upper,
            CASE_LOWER => NameCase::Lower,
            CASE_FIRST_UPPER => NameCase::FirstUpper,
            CASE_LOWER_SHORT => NameCase::LowerShort,
            _ => NameCase::Keep,
        };
        // SAFETY: the host's texts live through the call that hands them.
        let (masks, summary) = unsafe { (host_text(raw.text_masks), host_text(raw.summary)) };
        let text = match raw.text {
            TEXT_ALL => TextMode::All,
            TEXT_MASKS => TextMode::Masks(masks.to_string()),
            _ => TextMode::Off,
        };
        let resume = match raw.resume {
            RESUME_ON => Resume::On,
            RESUME_FROM => Resume::From(raw.resume_threshold),
            _ => Resume::Off,
        };
        Self {
            keep_time: flag(SETTINGS_KEEP_TIME),
            replace_invalid: flag(SETTINGS_REPLACE_INVALID),
            rights: flag(SETTINGS_SET_RIGHTS).then_some((raw.rights & 0o7777) as u16),
            add_x: flag(SETTINGS_ADD_X),
            ignore_rights_errors: flag(SETTINGS_IGNORE_RIGHTS_ERRORS),
            keep_read_only: flag(SETTINGS_KEEP_READ_ONLY),
            clear_archive: flag(SETTINGS_CLEAR_ARCHIVE),
            name_case,
            text,
            speed_limit: raw.speed_limit,
            resume,
            summary: summary.to_string(),
        }
    }

    /// The settings for the host, their texts in `kept` until the plugin's next call.
    pub(crate) fn raw(&self, kept: &mut Kept) -> NcTransferSettings {
        let flags = [
            (self.keep_time, SETTINGS_KEEP_TIME),
            (self.replace_invalid, SETTINGS_REPLACE_INVALID),
            (self.rights.is_some(), SETTINGS_SET_RIGHTS),
            (self.add_x, SETTINGS_ADD_X),
            (self.ignore_rights_errors, SETTINGS_IGNORE_RIGHTS_ERRORS),
            (self.keep_read_only, SETTINGS_KEEP_READ_ONLY),
            (self.clear_archive, SETTINGS_CLEAR_ARCHIVE),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |bits, (_, bit)| bits | bit);
        let name_case = match self.name_case {
            NameCase::Keep => CASE_KEEP,
            NameCase::Upper => CASE_UPPER,
            NameCase::Lower => CASE_LOWER,
            NameCase::FirstUpper => CASE_FIRST_UPPER,
            NameCase::LowerShort => CASE_LOWER_SHORT,
        };
        let (text, text_masks) = match &self.text {
            TextMode::Off => (TEXT_OFF, NcStr::EMPTY),
            TextMode::All => (TEXT_ALL, NcStr::EMPTY),
            TextMode::Masks(masks) => (TEXT_MASKS, kept.text(masks.clone())),
        };
        let (resume, resume_threshold) = match self.resume {
            Resume::Off => (RESUME_OFF, 0),
            Resume::On => (RESUME_ON, 0),
            Resume::From(size) => (RESUME_FROM, size),
        };
        NcTransferSettings {
            flags,
            name_case,
            text,
            text_masks,
            rights: self.rights.map_or(0, u32::from),
            speed_limit: self.speed_limit,
            resume,
            resume_threshold,
            summary: kept.text(self.summary.clone()),
        }
    }
}

/// What the program asks of [`Plugin::transfer_settings`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsRequest {
    /// The copy goes into the panel.
    pub upload: bool,
    pub moving: bool,
    /// The plugin's dialog over `settings`; else its defaults with no window.
    pub ask: bool,
    /// The settings the copy dialog has now (with `ask`).
    pub settings: TransferSettings,
}

pub(crate) unsafe extern "C" fn transfer_settings<P: Plugin>(
    raw: *mut c_void,
    instance: NcStr,
    flags: u32,
    settings: *mut NcTransferSettings,
) -> i32 {
    // SAFETY: the host passes back the state of this table.
    let state = unsafe { state::<P>(raw) };
    state.kept.clear();
    if settings.is_null() {
        return refuse(state, "No place for the settings".to_string());
    }
    // SAFETY: the host's text and settings live through the call.
    let (instance, given) = unsafe { (host_text(instance), TransferSettings::of(&*settings)) };
    let request = SettingsRequest {
        upload: flags & TRANSFER_UPLOAD != 0,
        moving: flags & TRANSFER_MOVE != 0,
        ask: flags & TRANSFER_ASK != 0,
        settings: given,
    };
    code(
        state,
        |plugin| plugin.transfer_settings(instance, &request),
        |state, chosen: TransferSettings| {
            let made = chosen.raw(&mut state.kept);
            // SAFETY: the host's place for the answer; its texts are kept until the plugin's next call.
            unsafe { *settings = made };
        },
    )
}

pub(crate) unsafe extern "C" fn checksum<P: Plugin>(
    raw: *mut c_void,
    instance: NcStr,
    path: NcStr,
    algorithms: NcStr,
    algorithm: *mut NcStr,
    sum: *mut NcStr,
) -> i32 {
    // SAFETY: the host passes back the state of this table.
    let state = unsafe { state::<P>(raw) };
    state.kept.clear();
    if algorithm.is_null() || sum.is_null() {
        return refuse(state, "No place for the sum".to_string());
    }
    // SAFETY: the host's texts live through the call.
    let (instance, path, algorithms) =
        unsafe { (host_text(instance), host_text(path), host_text(algorithms)) };
    let names: Vec<&str> = (algorithms.split(','))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    code(
        state,
        |plugin| plugin.checksum(instance, path, &names),
        |state, (used, hex): (String, String)| {
            let (used, hex) = (state.kept.text(used), state.kept.text(hex));
            // SAFETY: the host's places for the answer; the texts are kept until the next call.
            unsafe { (*algorithm, *sum) = (used, hex) };
        },
    )
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;
