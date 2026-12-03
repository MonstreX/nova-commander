//! NetBox's transfer settings for the program's copies (ADR-0037, API 16): the program's copy dialog
//! asks them of a panel it copies - the defaults kept ("Use same settings next time", the
//! configuration's "Transfer settings"), or NetBox's "Transfer settings" dialog over the ones it has -
//! and its engine applies them. What the engine has its own of (the file mask: "Use filter"; "New and
//! updated file(s) only": "Only newer file(s)"; "Transfer on background": Background) is left out.

use nc_plugin_sdk::{
    Error, ErrorKind, Host, NameCase as EngineCase, Resume as EngineResume, SettingsRequest,
    TextMode, TransferSettings, msg,
};

use crate::copy_dialog::SETTINGS_TITLE;
use crate::copy_params::{Attrs, CopyParams, NameCase, Resume, TransferMode};
use crate::options::copy_params;

/// What a direction of the copy cannot use (WinSCP's `UsableCopyParamAttrs`), and what the engine has
/// its own of.
fn attrs(request: &SettingsRequest) -> Attrs {
    let direction = match request.upload {
        true => Attrs::upload(request.moving),
        false => Attrs::download(),
    };
    direction.for_engine()
}

/// NetBox's settings as the engine's, its line of them as NetBox shows it.
pub fn settings_of(params: &CopyParams, attrs: Attrs) -> TransferSettings {
    let name_case = match params.name_case {
        NameCase::NoChange => EngineCase::Keep,
        NameCase::Upper => EngineCase::Upper,
        NameCase::Lower => EngineCase::Lower,
        NameCase::FirstUpper => EngineCase::FirstUpper,
        NameCase::LowerShort => EngineCase::LowerShort,
    };
    let text = match params.transfer_mode {
        TransferMode::Binary => TextMode::Off,
        TransferMode::Text => TextMode::All,
        TransferMode::Automatic => TextMode::Masks(params.ascii_mask.clone()),
    };
    let resume = match params.resume {
        Resume::On => EngineResume::On,
        Resume::Off => EngineResume::Off,
        Resume::Smart => EngineResume::From(params.resume_threshold),
    };
    TransferSettings {
        keep_time: params.preserve_time,
        replace_invalid: params.replace_invalid,
        rights: (params.preserve_rights && !attrs.no_rights).then_some(params.rights),
        add_x: params.add_x_to_dirs,
        ignore_rights_errors: params.ignore_perm_errors && !attrs.no_ignore_perm_errors,
        keep_read_only: params.preserve_read_only && !attrs.no_preserve_read_only,
        clear_archive: params.clear_archive && !attrs.no_clear_archive,
        name_case,
        text,
        speed_limit: u64::from(params.speed_limit),
        resume,
        summary: params.info(attrs),
    }
}

/// The engine's settings as NetBox's over `base`: what the engine's leave out, and what `attrs`'s
/// direction cannot use (the engine's settings have it off), kept from `base` - a download's reuse
/// keeps an upload's rights.
pub fn params_of(settings: &TransferSettings, base: CopyParams, attrs: Attrs) -> CopyParams {
    let name_case = match settings.name_case {
        EngineCase::Keep => NameCase::NoChange,
        EngineCase::Upper => NameCase::Upper,
        EngineCase::Lower => NameCase::Lower,
        EngineCase::FirstUpper => NameCase::FirstUpper,
        EngineCase::LowerShort => NameCase::LowerShort,
    };
    let (transfer_mode, ascii_mask) = match &settings.text {
        TextMode::Off => (TransferMode::Binary, base.ascii_mask.clone()),
        TextMode::All => (TransferMode::Text, base.ascii_mask.clone()),
        TextMode::Masks(masks) => (TransferMode::Automatic, masks.clone()),
    };
    let (resume, resume_threshold) = match settings.resume {
        EngineResume::On => (Resume::On, base.resume_threshold),
        EngineResume::Off => (Resume::Off, base.resume_threshold),
        EngineResume::From(size) => (Resume::Smart, size),
    };
    let (preserve_rights, rights) = match attrs.no_rights {
        true => (base.preserve_rights, base.rights),
        false => (
            settings.rights.is_some(),
            settings.rights.unwrap_or(base.rights),
        ),
    };
    let kept = |unusable: bool, from_base: bool, given: bool| match unusable {
        true => from_base,
        false => given,
    };
    CopyParams {
        preserve_time: settings.keep_time,
        replace_invalid: settings.replace_invalid,
        preserve_rights,
        rights,
        add_x_to_dirs: settings.add_x,
        ignore_perm_errors: kept(
            attrs.no_ignore_perm_errors,
            base.ignore_perm_errors,
            settings.ignore_rights_errors,
        ),
        preserve_read_only: kept(
            attrs.no_preserve_read_only,
            base.preserve_read_only,
            settings.keep_read_only,
        ),
        clear_archive: kept(
            attrs.no_clear_archive,
            base.clear_archive,
            settings.clear_archive,
        ),
        name_case,
        transfer_mode,
        ascii_mask,
        speed_limit: u32::try_from(settings.speed_limit).unwrap_or(u32::MAX),
        resume,
        resume_threshold,
        ..base
    }
}

/// What a session's server takes: `appends` (writes on at a file's end: SFTP, FTP's APPE; resume), `crlf`
/// (its lines end in CR/LF already, the session's "EOL type": the text mode changes nothing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Server {
    pub appends: bool,
    pub crlf: bool,
}

/// The program's question: the defaults kept, or NetBox's dialog over the settings the copy dialog
/// has (Esc: cancelled). A protocol that cannot write on at a file's end (SCP, WebDAV, S3) resumes
/// nothing, a CR/LF server takes no text mode; the dialog shows the user's choice all the same.
pub fn answer(
    host: &Host,
    request: &SettingsRequest,
    server: Server,
) -> Result<TransferSettings, Error> {
    let attrs = attrs(request);
    let kept = copy_params(host);
    if !request.ask {
        return Ok(for_server(settings_of(&kept, attrs), server));
    }
    let appends = server.appends;
    let mut given = params_of(&request.settings, kept.clone(), attrs);
    if server.crlf {
        (given.transfer_mode, given.ascii_mask) = (kept.transfer_mode, kept.ascii_mask.clone());
    }
    if !appends {
        (given.resume, given.resume_threshold) = (kept.resume, kept.resume_threshold);
    }
    match crate::transfer_settings::ask_reusable(host, SETTINGS_TITLE.text(), &given, attrs) {
        Some((chosen, reuse)) => {
            // NetBox's copy dialog's "Use same settings next time": the defaults from now on.
            if reuse {
                crate::options::save_copy_params(host, &chosen);
            }
            Ok(for_server(settings_of(&chosen, attrs), server))
        }
        None => Err(Error::new(
            ErrorKind::Cancelled,
            msg!(Cancelled, "Cancelled"),
        )),
    }
}

/// The settings as a server takes them: no resume where it cannot append, no text mode where its lines
/// end in CR/LF (NetBox's own copy: `text && !crlf`).
pub fn for_server(settings: TransferSettings, server: Server) -> TransferSettings {
    let resume = match server.appends {
        true => settings.resume,
        false => EngineResume::Off,
    };
    let text = match server.crlf {
        true => TextMode::Off,
        false => settings.text.clone(),
    };
    TransferSettings {
        resume,
        text,
        ..settings
    }
}

#[cfg(test)]
#[path = "engine_settings_tests.rs"]
mod tests;
