//! API 16's transfer settings on a table without a library: the settings handed and read back whole,
//! the flags, Esc, a plugin with none.

use std::cell::RefCell;
use std::mem::ManuallyDrop;

use nc_plugin_api::{
    CASE_UPPER, ERROR_CANCELLED, NcTransferSettings, RESUME_FROM, SETTINGS_KEEP_TIME,
    SETTINGS_SET_RIGHTS, TEXT_MASKS,
};

use super::*;
use crate::vfs::transfer_settings::{NameCase, Resume, TextMode, TransferSettings};

thread_local! {
    /// What the stubs were handed on this thread, one line a call.
    static HANDED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn handed() -> Vec<String> {
    HANDED.with(|handed| handed.borrow_mut().drain(..).collect())
}

fn hand(line: String) {
    HANDED.with(|handed| handed.borrow_mut().push(line));
}

static REASON: &str = "the plugin's reason";

unsafe extern "C" fn reason(_state: *mut c_void) -> NcStr {
    NcStr::new(REASON)
}

/// The flags and the settings handed kept; `code` answered, the plugin's settings written on 0.
/// # Safety
/// `settings` is the host's, valid through the call.
unsafe fn settled_with(
    instance: NcStr,
    flags: u32,
    settings: *mut NcTransferSettings,
    code: i32,
) -> i32 {
    // SAFETY: the host's settings live through the call.
    let given = unsafe { *settings };
    hand(format!(
        "{} {flags} {:o} {} [{}] [{}]",
        text(instance),
        given.rights,
        given.name_case,
        text(given.text_masks),
        text(given.summary)
    ));
    if code == 0 {
        let chosen = NcTransferSettings {
            flags: SETTINGS_SET_RIGHTS,
            name_case: CASE_UPPER,
            text: TEXT_MASKS,
            text_masks: NcStr::new("*.txt"),
            rights: 0o755,
            speed_limit: 2048,
            resume: RESUME_FROM,
            resume_threshold: 4096,
            summary: NcStr::new("Binary"),
        };
        // SAFETY: as above; the texts are static.
        unsafe { *settings = chosen };
    }
    code
}

unsafe extern "C" fn settled(
    _state: *mut c_void,
    instance: NcStr,
    flags: u32,
    settings: *mut NcTransferSettings,
) -> i32 {
    // SAFETY: the host's arguments of this call.
    unsafe { settled_with(instance, flags, settings, 0) }
}

unsafe extern "C" fn settled_cancelled(
    _state: *mut c_void,
    instance: NcStr,
    flags: u32,
    settings: *mut NcTransferSettings,
) -> i32 {
    // SAFETY: the host's arguments of this call.
    unsafe { settled_with(instance, flags, settings, ERROR_CANCELLED) }
}

unsafe extern "C" fn settled_failed(
    _state: *mut c_void,
    instance: NcStr,
    flags: u32,
    settings: *mut NcTransferSettings,
) -> i32 {
    // SAFETY: the host's arguments of this call.
    unsafe { settled_with(instance, flags, settings, -3) }
}

type Settle = unsafe extern "C" fn(*mut c_void, NcStr, u32, *mut NcTransferSettings) -> i32;

/// A plugin of this table "started" without a library of its own (kernel32's stands in). Never
/// dropped: it has no host's table or context to free, and its `release` is not to be called.
fn loaded(settle: Settle) -> ManuallyDrop<Loaded> {
    loaded_with(|plugin| plugin.transfer_settings = settle)
}

/// As [`loaded`], its table as `change` makes it.
fn loaded_with(change: impl FnOnce(&mut NcPlugin)) -> ManuallyDrop<Loaded> {
    let mut plugin = table(API_VERSION, size_of::<NcPlugin>());
    change(&mut plugin);
    plugin.last_error = reason;
    let plugin: &'static NcPlugin = Box::leak(Box::new(plugin));
    let system = crate::platform::process::system_folder();
    let library = Library::open(&system.join("System32").join("kernel32.dll")).unwrap();
    ManuallyDrop::new(Loaded {
        table: plugin,
        host: std::ptr::null_mut(),
        context: std::ptr::null_mut(),
        _library: library,
    })
}

fn given() -> TransferSettings {
    TransferSettings {
        rights: Some(0o640),
        name_case: NameCase::Lower,
        text: TextMode::Masks("*.ini".to_string()),
        summary: "Text".to_string(),
        ..TransferSettings::default()
    }
}

#[test]
fn the_settings_go_over_whole_and_come_back_whole() {
    let plugin = loaded(settled);
    let how = SettingsAsk {
        upload: true,
        moving: false,
        ask: true,
    };
    let chosen = plugin.transfer_settings("r1", how, &given()).unwrap();
    assert_eq!(
        handed(),
        ["r1 5 640 2 [*.ini] [Text]"],
        "upload | ask, the given ones"
    );
    let chosen = chosen.expect("chosen");
    assert_eq!(chosen.rights, Some(0o755));
    assert!(!chosen.keep_time, "only the flags written: no KEEP_TIME");
    assert_eq!(chosen.name_case, NameCase::Upper);
    assert_eq!(chosen.text, TextMode::Masks("*.txt".to_string()));
    assert_eq!(
        (chosen.speed_limit, chosen.resume),
        (2048, Resume::From(4096))
    );
    assert_eq!(chosen.summary, "Binary");
    let defaults = SettingsAsk {
        moving: true,
        ..SettingsAsk::default()
    };
    plugin
        .transfer_settings("r2", defaults, &TransferSettings::default())
        .unwrap();
    let line = handed().remove(0);
    assert!(line.starts_with("r2 2 0 0 [] []"), "{line}");
    assert_eq!(SETTINGS_KEEP_TIME, 1, "the default's only flag");
}

#[test]
fn esc_is_none_a_failure_its_reason_none_kept_the_defaults() {
    let plugin = loaded(settled_cancelled);
    let how = SettingsAsk {
        ask: true,
        ..SettingsAsk::default()
    };
    assert_eq!(plugin.transfer_settings("r1", how, &given()), Ok(None));
    let plugin = loaded(settled_failed);
    assert_eq!(
        plugin.transfer_settings("r1", how, &given()),
        Err(REASON.to_string())
    );
    let plugin = loaded(super::no_transfer_settings);
    assert_eq!(
        plugin.transfer_settings("r1", how, &given()),
        Ok(Some(TransferSettings::default())),
        "a plugin with none: the program's defaults"
    );
    assert_eq!(handed().len(), 2);
}

/// The names asked for kept; `answer` written as the sum's algorithm and value.
/// # Safety
/// The places are the host's, valid through the call.
unsafe fn summed_with(
    algorithms: NcStr,
    algorithm: *mut NcStr,
    sum: *mut NcStr,
    answer: (&'static str, &'static str),
) -> i32 {
    hand(text(algorithms));
    // SAFETY: the host's places; the texts are static.
    unsafe {
        *algorithm = NcStr::new(answer.0);
        *sum = NcStr::new(answer.1);
    }
    0
}

unsafe extern "C" fn summed(
    _state: *mut c_void,
    _instance: NcStr,
    _path: NcStr,
    algorithms: NcStr,
    algorithm: *mut NcStr,
    sum: *mut NcStr,
) -> i32 {
    // SAFETY: the host's arguments of this call.
    unsafe { summed_with(algorithms, algorithm, sum, ("sha-256", "DA39A3EE")) }
}

unsafe extern "C" fn summed_unasked(
    _state: *mut c_void,
    _instance: NcStr,
    _path: NcStr,
    algorithms: NcStr,
    algorithm: *mut NcStr,
    sum: *mut NcStr,
) -> i32 {
    // SAFETY: the host's arguments of this call.
    unsafe { summed_with(algorithms, algorithm, sum, ("CRC32", "1234")) }
}

fn sum_of(sum: super::super::panel_calls::FileAnswer) -> Option<(String, String)> {
    match sum {
        super::super::panel_calls::FileAnswer::Sum(sum) => sum,
        _ => panic!("a sum's answer"),
    }
}

#[test]
fn the_servers_sum_in_a_name_asked_for() {
    let asked = ["SHA-256".to_string(), "SHA-512".to_string()];
    let (instance, path) = (NcStr::new("r1"), NcStr::new("/a"));
    let plugin = loaded_with(|plugin| plugin.checksum = summed);
    let sum = sum_of(plugin.checksum(instance, path, &asked).unwrap());
    assert_eq!(sum, Some(("SHA-256".to_string(), "da39a3ee".to_string())));
    assert_eq!(handed(), ["SHA-256,SHA-512"]);
    let plugin = loaded_with(|plugin| plugin.checksum = summed_unasked);
    let unasked = sum_of(plugin.checksum(instance, path, &asked).unwrap());
    assert_eq!(unasked, None, "a sum not asked for cannot be compared");
    let plugin = loaded_with(|_| {});
    let none = sum_of(plugin.checksum(instance, path, &asked).unwrap());
    assert_eq!(none, None, "a plugin without sums");
}
