//! A copy's transfer settings of a panel the program copies and the server's sum of a file (API 16,
//! ADR-0037): the settings both ways across the ABI, the plugin's defaults or its dialog, its sum.

use nc_plugin_api::{
    CASE_FIRST_UPPER, CASE_KEEP, CASE_LOWER, CASE_LOWER_SHORT, CASE_UPPER, ERROR_CANCELLED,
    ERROR_UNSUPPORTED, NcStr, NcTransferSettings, RESUME_FROM, RESUME_OFF, RESUME_ON,
    SETTINGS_ADD_X, SETTINGS_CLEAR_ARCHIVE, SETTINGS_IGNORE_RIGHTS_ERRORS, SETTINGS_KEEP_READ_ONLY,
    SETTINGS_KEEP_TIME, SETTINGS_REPLACE_INVALID, SETTINGS_SET_RIGHTS, TEXT_ALL, TEXT_MASKS,
    TEXT_OFF, TRANSFER_ASK, TRANSFER_MOVE, TRANSFER_UPLOAD,
};

use std::io;

use super::panel_calls::{FileAnswer, error};
use super::{Loaded, text};
use crate::vfs::transfer_settings::{NameCase, Resume, TextMode, TransferSettings};

/// What the program asks of the plugin's transfer settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettingsAsk {
    /// The copy goes into the panel.
    pub upload: bool,
    pub moving: bool,
    /// Its dialog over the settings given; else its defaults.
    pub ask: bool,
}

impl SettingsAsk {
    fn flags(self) -> u32 {
        [
            (self.upload, TRANSFER_UPLOAD),
            (self.moving, TRANSFER_MOVE),
            (self.ask, TRANSFER_ASK),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |flags, (_, flag)| flags | flag)
    }
}

/// The plugin's settings as the program reads them (its texts copied at once).
fn settings_of(raw: &NcTransferSettings) -> TransferSettings {
    let flag = |flag: u32| raw.flags & flag != 0;
    let name_case = match raw.name_case {
        CASE_UPPER => NameCase::Upper,
        CASE_LOWER => NameCase::Lower,
        CASE_FIRST_UPPER => NameCase::FirstUpper,
        CASE_LOWER_SHORT => NameCase::LowerShort,
        _ => NameCase::Keep,
    };
    let text_mode = match raw.text {
        TEXT_ALL => TextMode::All,
        TEXT_MASKS => TextMode::Masks(text(raw.text_masks)),
        _ => TextMode::Off,
    };
    let resume = match raw.resume {
        RESUME_ON => Resume::On,
        RESUME_FROM => Resume::From(raw.resume_threshold),
        _ => Resume::Off,
    };
    TransferSettings {
        keep_time: flag(SETTINGS_KEEP_TIME),
        replace_invalid: flag(SETTINGS_REPLACE_INVALID),
        rights: flag(SETTINGS_SET_RIGHTS).then_some((raw.rights & 0o7777) as u16),
        add_x: flag(SETTINGS_ADD_X),
        ignore_rights_errors: flag(SETTINGS_IGNORE_RIGHTS_ERRORS),
        keep_read_only: flag(SETTINGS_KEEP_READ_ONLY),
        clear_archive: flag(SETTINGS_CLEAR_ARCHIVE),
        name_case,
        text: text_mode,
        speed_limit: raw.speed_limit,
        resume,
        summary: text(raw.summary),
    }
}

/// The settings as the ABI hands them to the plugin, their texts borrowed from `settings`.
fn raw_settings(settings: &TransferSettings) -> NcTransferSettings {
    let flags = [
        (settings.keep_time, SETTINGS_KEEP_TIME),
        (settings.replace_invalid, SETTINGS_REPLACE_INVALID),
        (settings.rights.is_some(), SETTINGS_SET_RIGHTS),
        (settings.add_x, SETTINGS_ADD_X),
        (settings.ignore_rights_errors, SETTINGS_IGNORE_RIGHTS_ERRORS),
        (settings.keep_read_only, SETTINGS_KEEP_READ_ONLY),
        (settings.clear_archive, SETTINGS_CLEAR_ARCHIVE),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .fold(0, |flags, (_, flag)| flags | flag);
    let name_case = match settings.name_case {
        NameCase::Keep => CASE_KEEP,
        NameCase::Upper => CASE_UPPER,
        NameCase::Lower => CASE_LOWER,
        NameCase::FirstUpper => CASE_FIRST_UPPER,
        NameCase::LowerShort => CASE_LOWER_SHORT,
    };
    let (text_mode, text_masks) = match &settings.text {
        TextMode::Off => (TEXT_OFF, NcStr::EMPTY),
        TextMode::All => (TEXT_ALL, NcStr::EMPTY),
        TextMode::Masks(masks) => (TEXT_MASKS, NcStr::new(masks)),
    };
    let (resume, resume_threshold) = match settings.resume {
        Resume::Off => (RESUME_OFF, 0),
        Resume::On => (RESUME_ON, 0),
        Resume::From(size) => (RESUME_FROM, size),
    };
    NcTransferSettings {
        flags,
        name_case,
        text: text_mode,
        text_masks,
        rights: settings.rights.map_or(0, u32::from),
        speed_limit: settings.speed_limit,
        resume,
        resume_threshold,
        summary: NcStr::new(&settings.summary),
    }
}

impl Loaded {
    /// The transfer settings of the panel `instance`: its defaults, or (`how.ask`) its dialog over
    /// `given` - the settings chosen, none for Esc; a plugin that has none answers the program's
    /// defaults; else its reason. Not quiet with `ask`: its dialog is shown.
    pub fn transfer_settings(
        &self,
        instance: &str,
        how: SettingsAsk,
        given: &TransferSettings,
    ) -> Result<Option<TransferSettings>, String> {
        let table = self.table();
        let mut raw = raw_settings(given);
        // SAFETY: the plugin's own table and state; the texts and the settings live through the call.
        let code = unsafe {
            (table.transfer_settings)(table.state, NcStr::new(instance), how.flags(), &raw mut raw)
        };
        match code {
            // Read before the plugin's next call, as every text of a plugin (lossy, capped).
            0 => Ok(Some(settings_of(&raw))),
            ERROR_CANCELLED => Ok(None),
            ERROR_UNSUPPORTED => Ok(Some(TransferSettings::default())),
            _ => Err(self.last_error()),
        }
    }

    /// The server's sum of the file `path` of the panel `instance` in one of `algorithms` (best first):
    /// the algorithm and the sum in lower-case hexadecimal; none when it counts none of them.
    pub(super) fn checksum(
        &self,
        instance: NcStr,
        path: NcStr,
        algorithms: &[String],
    ) -> io::Result<FileAnswer> {
        let table = self.table();
        let names = algorithms.join(",");
        let (mut algorithm, mut sum) = (NcStr::EMPTY, NcStr::EMPTY);
        // SAFETY: the plugin's own table and state; the texts and the places live through the call.
        let code = unsafe {
            (table.checksum)(
                table.state,
                instance,
                path,
                NcStr::new(&names),
                &raw mut algorithm,
                &raw mut sum,
            )
        };
        match code {
            0 => {
                let (algorithm, sum) = (text(algorithm), text(sum).to_ascii_lowercase());
                // A name not asked for, or no sum, is none: the program cannot compare it.
                let known = (algorithms.iter()).any(|name| name.eq_ignore_ascii_case(&algorithm));
                let found =
                    (known && !sum.is_empty()).then(|| (algorithm.to_ascii_uppercase(), sum));
                Ok(FileAnswer::Sum(found))
            }
            ERROR_UNSUPPORTED => Ok(FileAnswer::Sum(None)),
            _ => Err(error(code, self.last_error())),
        }
    }
}
