//! The transfer settings and the server's sum through the table: the settings both ways whole, the
//! request's flags, a dialog stopped by Esc, a plugin with neither refusing as unsupported.
use super::*;
use crate::api::{
    API_VERSION, ERROR_CANCELLED, ERROR_UNSUPPORTED, NcPlugin, RIGHTS_GIVEN, SETTINGS_SET_RIGHTS,
};
use crate::panel::{Error, ErrorKind};
use crate::tests::{host, text};
use crate::{Host, Info, entry};

/// Keeps what it was asked; its defaults name every setting, its dialog upper-cases the names.
#[derive(Default)]
struct Remote {
    asked: Vec<(String, SettingsRequest)>,
    sums: Vec<(String, Vec<String>)>,
}

fn every_setting() -> TransferSettings {
    TransferSettings {
        keep_time: false,
        replace_invalid: true,
        rights: Some(0o750),
        add_x: true,
        ignore_rights_errors: true,
        keep_read_only: true,
        clear_archive: true,
        name_case: NameCase::LowerShort,
        text: TextMode::Masks("*.txt,*.ini".to_string()),
        speed_limit: 1024 * 1024,
        resume: Resume::From(100 * 1024),
        summary: "Transfer type: Automatic".to_string(),
    }
}

impl Plugin for Remote {
    fn new(_host: Host) -> Self {
        Self::default()
    }

    fn info(&self) -> Info {
        Info::default()
    }

    fn transfer_settings(
        &mut self,
        instance: &str,
        request: &SettingsRequest,
    ) -> Result<TransferSettings, Error> {
        self.asked.push((instance.to_string(), request.clone()));
        match (request.ask, request.settings.speed_limit) {
            (true, 1) => Err(Error::new(ErrorKind::Cancelled, "Esc")),
            (true, _) => Ok(TransferSettings {
                name_case: NameCase::Upper,
                ..request.settings.clone()
            }),
            (false, _) => Ok(every_setting()),
        }
    }

    fn checksum(
        &mut self,
        _instance: &str,
        path: &str,
        algorithms: &[&str],
    ) -> Result<(String, String), Error> {
        let names = algorithms.iter().map(|name| (*name).to_string()).collect();
        self.sums.push((path.to_string(), names));
        match algorithms.contains(&"sha1") {
            true => Ok(("sha1".to_string(), "da39a3ee".to_string())),
            false => Err(Error::new(ErrorKind::Unsupported, "no such sum")),
        }
    }
}

/// Answers as the SDK does for any plugin.
struct Plain;

impl Plugin for Plain {
    fn new(_host: Host) -> Self {
        Self
    }

    fn info(&self) -> Info {
        Info::default()
    }
}

fn table<P: Plugin>(host: &crate::api::NcHost) -> &'static NcPlugin {
    // SAFETY: the host's table outlives the plugin in each test, released at its end.
    unsafe { &*entry::<P>(host) }
}

fn settings_of(table: &NcPlugin, flags: u32, given: &mut NcTransferSettings) -> i32 {
    // SAFETY: the table's own state; the settings live through the call.
    unsafe { (table.transfer_settings)(table.state, NcStr::new("r1"), flags, given) }
}

fn plugin<P>(table: &NcPlugin) -> &P {
    // SAFETY: the table's own state, not released yet, no call running.
    unsafe { &(*table.state.cast::<crate::State<P>>()).plugin }
}

#[test]
fn the_defaults_come_back_whole() {
    let host = host(API_VERSION);
    let table = table::<Remote>(&host);
    let mut raw = NcTransferSettings::DEFAULT;
    assert_eq!(
        settings_of(table, TRANSFER_UPLOAD | TRANSFER_MOVE, &mut raw),
        0
    );
    assert_eq!(raw.flags & SETTINGS_SET_RIGHTS, SETTINGS_SET_RIGHTS);
    assert_eq!((raw.rights, raw.name_case), (0o750, CASE_LOWER_SHORT));
    assert_eq!(text(raw.text_masks), "*.txt,*.ini");
    assert_eq!(text(raw.summary), "Transfer type: Automatic");
    assert_eq!(
        (raw.resume, raw.resume_threshold),
        (RESUME_FROM, 100 * 1024)
    );
    assert_eq!(
        TransferSettings::of(&raw),
        every_setting(),
        "read back as written"
    );
    let (instance, request) = &plugin::<Remote>(table).asked[0];
    assert_eq!(instance, "r1");
    assert!(request.upload && request.moving && !request.ask);
    // SAFETY: the table's own state, released once.
    unsafe { (table.release)(table.state) };
}

#[test]
fn the_dialog_gets_the_settings_given_and_esc_cancels() {
    let host = host(API_VERSION);
    let table = table::<Remote>(&host);
    let mut kept = Kept::default();
    let given = TransferSettings {
        text: TextMode::All,
        ..TransferSettings::default()
    };
    let mut raw = given.raw(&mut kept);
    assert_eq!(settings_of(table, TRANSFER_ASK, &mut raw), 0);
    let chosen = TransferSettings::of(&raw);
    assert_eq!(chosen.name_case, NameCase::Upper);
    assert_eq!(chosen.text, TextMode::All, "the settings given kept");
    let (_, request) = &plugin::<Remote>(table).asked[0];
    assert!(request.ask && !request.upload && !request.moving);
    assert_eq!(request.settings, given);
    let stopped = TransferSettings {
        speed_limit: 1,
        ..TransferSettings::default()
    };
    let mut raw = stopped.raw(&mut kept);
    assert_eq!(settings_of(table, TRANSFER_ASK, &mut raw), ERROR_CANCELLED);
    assert_eq!(raw.speed_limit, 1, "nothing written back");
    // SAFETY: the table's own state, released once.
    unsafe { (table.release)(table.state) };
}

#[test]
fn the_defaults_are_the_abis() {
    let settings = TransferSettings::default();
    assert!(settings.keep_time && !settings.replace_invalid);
    assert_eq!(settings.rights, None);
    assert_eq!(settings.text, TextMode::Off);
    assert_eq!(settings.resume, Resume::Off);
    let mut kept = Kept::default();
    let raw = TransferSettings {
        rights: Some(0),
        ..settings
    }
    .raw(&mut kept);
    assert_eq!(
        raw.flags & SETTINGS_SET_RIGHTS,
        SETTINGS_SET_RIGHTS,
        "rights of 0 are given"
    );
    assert_eq!(RIGHTS_GIVEN & 0o7777, 0, "the mark is above the rights");
}

#[test]
fn the_servers_sum_and_its_name() {
    let host = host(API_VERSION);
    let table = table::<Remote>(&host);
    let (mut algorithm, mut sum) = (NcStr::EMPTY, NcStr::EMPTY);
    let ask = |names: &str, algorithm: &mut NcStr, sum: &mut NcStr| {
        // SAFETY: the table's own state; the texts and the places live through the call.
        unsafe {
            (table.checksum)(
                table.state,
                NcStr::new("r1"),
                NcStr::new("/a.txt"),
                NcStr::new(names),
                algorithm,
                sum,
            )
        }
    };
    assert_eq!(ask("sha256, sha1,md5", &mut algorithm, &mut sum), 0);
    assert_eq!(
        (text(algorithm), text(sum)),
        ("sha1".into(), "da39a3ee".into())
    );
    assert_eq!(ask("md5", &mut algorithm, &mut sum), ERROR_UNSUPPORTED);
    let (path, names) = &plugin::<Remote>(table).sums[0];
    assert_eq!(
        (path.as_str(), names.as_slice()),
        (
            "/a.txt",
            &["sha256".to_string(), "sha1".into(), "md5".into()][..]
        )
    );
    // SAFETY: the table's own state; a null place is refused.
    let none = unsafe {
        (table.checksum)(
            table.state,
            NcStr::EMPTY,
            NcStr::EMPTY,
            NcStr::EMPTY,
            std::ptr::null_mut(),
            &raw mut sum,
        )
    };
    assert_eq!(none, ERROR_UNSUPPORTED);
    // SAFETY: the table's own state, released once.
    unsafe { (table.release)(table.state) };
}

#[test]
fn a_plugin_with_neither_refuses_both() {
    let host = host(API_VERSION);
    let table = table::<Plain>(&host);
    let mut raw = NcTransferSettings::DEFAULT;
    assert_eq!(settings_of(table, 0, &mut raw), ERROR_UNSUPPORTED);
    // SAFETY: the table's own state; a null place is refused.
    let none =
        unsafe { (table.transfer_settings)(table.state, NcStr::EMPTY, 0, std::ptr::null_mut()) };
    assert_eq!(none, ERROR_UNSUPPORTED);
    let (mut algorithm, mut sum) = (NcStr::EMPTY, NcStr::EMPTY);
    // SAFETY: the table's own state; the texts and the places live through the call.
    let code = unsafe {
        (table.checksum)(
            table.state,
            NcStr::EMPTY,
            NcStr::new("/a"),
            NcStr::new("md5"),
            &raw mut algorithm,
            &raw mut sum,
        )
    };
    assert_eq!(code, ERROR_UNSUPPORTED);
    // SAFETY: the table's own state, released once.
    unsafe { (table.release)(table.state) };
}
