//! A file's Authenticode signature checked as Integrity Checker checks it (`VerifyPeSignature`, ADR-0035):
//! Windows' `WinVerifyTrust` with the generic verify action, no window, no revocation check.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_FILE_INFO, WTD_CHOICE_FILE,
    WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE, WinVerifyTrust,
};

/// The file's signature checked: 0 when it is valid, else Windows' code of why not
/// (`TRUST_E_NOSIGNATURE`, `TRUST_E_BAD_DIGEST`, `CERT_E_UNTRUSTEDROOT`...).
pub fn verify_signature(path: &Path) -> i32 {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: u32::try_from(size_of::<WINTRUST_FILE_INFO>()).unwrap_or(0),
        pcwszFilePath: wide.as_ptr(),
        ..WINTRUST_FILE_INFO::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: u32::try_from(size_of::<WINTRUST_DATA>()).unwrap_or(0),
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..WINTRUST_DATA::default()
    };
    data.Anonymous.pFile = &raw mut file;
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: `data` and `file` are filled as the call wants them and live through it; `wide` is the
    // path ended by a 0, alive while `file` points at it; no window is given.
    let status = unsafe {
        WinVerifyTrust(
            std::ptr::null_mut(),
            &raw mut action,
            (&raw mut data).cast(),
        )
    };
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    // SAFETY: the same data, its state closed as the verify left it.
    let _ = unsafe {
        WinVerifyTrust(
            std::ptr::null_mut(),
            &raw mut action,
            (&raw mut data).cast(),
        )
    };
    status
}

#[cfg(test)]
#[path = "trust_tests.rs"]
mod tests;
