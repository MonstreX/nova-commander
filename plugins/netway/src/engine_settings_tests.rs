//! NetBox's transfer settings as the program's engine takes them and back: WinSCP's defaults, every
//! setting both ways, what a direction cannot use left out.

use super::*;

#[test]
fn winscps_defaults_as_the_engines() {
    let settings = settings_of(&CopyParams::default(), Attrs::upload(false));
    assert!(settings.keep_time && settings.replace_invalid);
    assert_eq!(settings.rights, None, "no permissions set by default");
    assert_eq!(settings.text, TextMode::Off);
    assert_eq!(settings.name_case, EngineCase::Keep);
    assert_eq!(settings.resume, EngineResume::From(100 * 1024));
    assert_eq!(settings.speed_limit, 0);
    assert!(
        settings.summary.starts_with("Transfer type: Binary"),
        "{}",
        settings.summary
    );
}

#[test]
fn every_setting_goes_there_and_back() {
    let params = CopyParams {
        preserve_time: false,
        replace_invalid: false,
        preserve_rights: true,
        rights: 0o750,
        add_x_to_dirs: false,
        ignore_perm_errors: true,
        clear_archive: true,
        name_case: NameCase::FirstUpper,
        transfer_mode: TransferMode::Automatic,
        ascii_mask: "*.txt; *.ini".to_string(),
        speed_limit: 64 * 1024,
        resume: Resume::On,
        file_mask: "*.c".to_string(),
        temp_path: "C:\\spool".to_string(),
        ..CopyParams::default()
    };
    let settings = settings_of(&params, Attrs::upload(false));
    assert_eq!(settings.rights, Some(0o750));
    assert!(settings.ignore_rights_errors && settings.clear_archive && !settings.add_x);
    assert_eq!(settings.text, TextMode::Masks("*.txt; *.ini".to_string()));
    assert_eq!(settings.name_case, EngineCase::FirstUpper);
    assert_eq!(
        (settings.speed_limit, settings.resume),
        (64 * 1024, EngineResume::On)
    );
    let back = params_of(&settings, CopyParams::default(), Attrs::upload(false));
    let expected = CopyParams {
        file_mask: String::new(),
        temp_path: String::new(),
        ..params
    };
    assert_eq!(back, expected, "the base's own (mask, spool) from the base");
}

#[test]
fn a_downloads_settings_leave_out_what_it_cannot_use() {
    let params = CopyParams {
        preserve_rights: true,
        clear_archive: true,
        ignore_perm_errors: true,
        preserve_read_only: true,
        ..CopyParams::default()
    };
    let down = settings_of(&params, Attrs::download());
    assert_eq!(down.rights, None, "a download sets no server's rights");
    assert!(!down.clear_archive && !down.ignore_rights_errors);
    assert!(down.keep_read_only);
    let up = settings_of(&params, Attrs::upload(true));
    assert!(
        !up.keep_read_only && !up.clear_archive,
        "a move's sources go"
    );
    assert_eq!(up.rights, Some(params.rights));
}

#[test]
fn texts_and_resumes_back_keep_the_bases_others() {
    let base = CopyParams {
        ascii_mask: "*.md".to_string(),
        resume_threshold: 5,
        ..CopyParams::default()
    };
    let settings = TransferSettings {
        text: TextMode::All,
        resume: EngineResume::Off,
        ..TransferSettings::default()
    };
    let back = params_of(&settings, base, Attrs::upload(false));
    assert_eq!(back.transfer_mode, TransferMode::Text);
    assert_eq!(
        back.ascii_mask, "*.md",
        "the masks kept for Automatic later"
    );
    assert_eq!((back.resume, back.resume_threshold), (Resume::Off, 5));
}

/// Each case, text mode and resume of NetBox's as the engine's own of the same meaning, and back.
#[test]
fn each_case_text_mode_and_resume_maps_to_its_own() {
    let cases = [
        (NameCase::NoChange, EngineCase::Keep),
        (NameCase::Upper, EngineCase::Upper),
        (NameCase::Lower, EngineCase::Lower),
        (NameCase::FirstUpper, EngineCase::FirstUpper),
        (NameCase::LowerShort, EngineCase::LowerShort),
    ];
    for (name_case, engine) in cases {
        let params = CopyParams {
            name_case,
            ..CopyParams::default()
        };
        let settings = settings_of(&params, Attrs::upload(false));
        assert_eq!(settings.name_case, engine, "{name_case:?}");
        let back = params_of(&settings, CopyParams::default(), Attrs::upload(false));
        assert_eq!(back.name_case, name_case);
    }
    let modes = [
        (TransferMode::Binary, TextMode::Off),
        (TransferMode::Text, TextMode::All),
        (TransferMode::Automatic, TextMode::Masks("*.md".to_string())),
    ];
    for (transfer_mode, text) in modes {
        let params = CopyParams {
            transfer_mode,
            ascii_mask: "*.md".to_string(),
            ..CopyParams::default()
        };
        let settings = settings_of(&params, Attrs::download());
        assert_eq!(settings.text, text, "{transfer_mode:?}");
        assert_eq!(
            params_of(&settings, params.clone(), Attrs::download()),
            params
        );
    }
    let resumes = [
        (Resume::On, EngineResume::On),
        (Resume::Off, EngineResume::Off),
        (Resume::Smart, EngineResume::From(7)),
    ];
    for (resume, engine) in resumes {
        let params = CopyParams {
            resume,
            resume_threshold: 7,
            ..CopyParams::default()
        };
        let settings = settings_of(&params, Attrs::download());
        assert_eq!(settings.resume, engine, "{resume:?}");
        assert_eq!(
            params_of(&settings, params.clone(), Attrs::download()),
            params
        );
    }
}

/// No rights given back as NetBox's "Set permissions" off, its rights the base's; a folder's X as set;
/// a speed past NetBox's field the largest it holds.
#[test]
fn rights_x_and_speed_come_back_as_netbox_keeps_them() {
    let settings = settings_of(&CopyParams::default(), Attrs::upload(false));
    assert!(settings.add_x, "WinSCP adds X to folders by default");
    let base = CopyParams {
        rights: 0o711,
        ..CopyParams::default()
    };
    let back = params_of(&settings, base, Attrs::upload(false));
    assert!(!back.preserve_rights);
    assert_eq!(back.rights, 0o711, "the base's");
    assert!(back.add_x_to_dirs);
    let fast = TransferSettings {
        speed_limit: u64::from(u32::MAX) + 1,
        ..TransferSettings::default()
    };
    let back = params_of(&fast, CopyParams::default(), Attrs::upload(false));
    assert_eq!(back.speed_limit, u32::MAX);
    let read_only = CopyParams {
        preserve_read_only: true,
        ..CopyParams::default()
    };
    let down = settings_of(&read_only, Attrs::download());
    assert!(params_of(&down, CopyParams::default(), Attrs::download()).preserve_read_only);
}

#[test]
fn a_protocol_that_cannot_append_resumes_nothing() {
    let settings = settings_of(&CopyParams::default(), Attrs::upload(false));
    let server = |appends| Server {
        appends,
        crlf: false,
    };
    let kept = for_server(settings.clone(), server(true));
    assert_eq!(kept.resume, EngineResume::From(100 * 1024));
    let without = for_server(settings, server(false));
    assert_eq!(without.resume, EngineResume::Off);
    assert_eq!(without.summary, kept.summary, "nothing else changes");
}

/// The second review: a server whose lines end in CR/LF (the session's "EOL type") takes no text mode,
/// as NetBox's own copy (`text && !crlf`); its other settings stay.
#[test]
fn a_crlf_server_takes_no_text_mode() {
    let params = CopyParams {
        transfer_mode: TransferMode::Text,
        ..CopyParams::default()
    };
    let settings = settings_of(&params, Attrs::upload(false));
    let lf = for_server(
        settings.clone(),
        Server {
            appends: true,
            crlf: false,
        },
    );
    assert_eq!(lf.text, TextMode::All);
    let crlf = for_server(
        settings,
        Server {
            appends: true,
            crlf: true,
        },
    );
    assert_eq!(crlf.text, TextMode::Off);
    assert_eq!(crlf.resume, lf.resume, "resume as it was");
}

/// The second review: "Use same settings next time" on a download keeps an upload's rights, ignored
/// errors and archive bit (a download's settings have them off), and an upload's keeps a download's
/// read-only.
#[test]
fn a_directions_reuse_keeps_the_other_directions_settings() {
    let saved = CopyParams {
        preserve_rights: true,
        rights: 0o644,
        ignore_perm_errors: true,
        clear_archive: true,
        preserve_read_only: true,
        ..CopyParams::default()
    };
    let down = settings_of(&saved, Attrs::download());
    assert_eq!(params_of(&down, saved.clone(), Attrs::download()), saved);
    let up = settings_of(&saved, Attrs::upload(false));
    assert_eq!(params_of(&up, saved.clone(), Attrs::upload(false)), saved);
    let moving = settings_of(&saved, Attrs::upload(true));
    assert!(params_of(&moving, saved.clone(), Attrs::upload(true)).clear_archive);
}

/// The second review: the engine has its own filter, "Only newer" and totals - NetBox's file mask,
/// "New and updated files only" and "Do not calculate transfer size" stay out of the copy dialog's
/// line rather than promise what the copy does not do.
#[test]
fn the_engines_line_promises_no_mask_or_newer_only() {
    let params = CopyParams {
        include_mask: "*.txt".to_string(),
        newer_only: true,
        calculate_size: false,
        ..CopyParams::default()
    };
    let netbox = params.info(Attrs::download());
    assert!(
        netbox.contains("*.txt") && netbox.contains("New and updated"),
        "{netbox}"
    );
    let engine = settings_of(&params, Attrs::download().for_engine()).summary;
    assert_eq!(engine, "Transfer type: Binary");
}
