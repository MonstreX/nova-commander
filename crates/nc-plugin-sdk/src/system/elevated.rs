//! A program of the system's run as administrator for a change the user's rights refuse (U13e, ADR-0041:
//! the registry plugin's writes under `HKEY_LOCAL_MACHINE` by `reg.exe`). Only from the system's own
//! folder, as the system names it: never by a variable the user's other programs could change.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    ShellExecuteExW,
};

/// The system's folder (`C:\Windows\System32`).
pub fn system_folder() -> io::Result<PathBuf> {
    let mut buffer = [0u16; 1024];
    let room = u32::try_from(buffer.len()).unwrap_or(0);
    // SAFETY: the buffer holds `room` characters.
    let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), room) };
    match buffer.get(..usize::try_from(length).unwrap_or(usize::MAX)) {
        Some(path) if !path.is_empty() => Ok(PathBuf::from(OsString::from_wide(path))),
        _ => Err(io::Error::last_os_error()),
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The system's program `name` (`reg.exe`) run with `arguments` as administrator, its window hidden
/// (the system asks the user first as it is set to), and waited for: its exit code. `Interrupted` when
/// the user refused the system's question. Once started it is waited for to its end: what it was given to
/// read must not change under it, and what it did must not go untold.
pub fn run_elevated(name: &str, arguments: &str) -> io::Result<u32> {
    let verb = wide("runas");
    let file = wide(&system_folder()?.join(name).to_string_lossy());
    let parameters = wide(arguments);
    // SAFETY: a zeroed SHELLEXECUTEINFOW is its documented empty state (null pointers, zero numbers).
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = u32::try_from(size_of::<SHELLEXECUTEINFOW>()).unwrap_or(0);
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = parameters.as_ptr();
    // SW_HIDE.
    info.nShow = 0;
    // SAFETY: the texts are NUL-terminated and live through the call; the struct is filled above.
    if unsafe { ShellExecuteExW(&raw mut info) } == 0 {
        let error = io::Error::last_os_error();
        let refused = error.raw_os_error() == i32::try_from(ERROR_CANCELLED).ok();
        return Err(if refused {
            io::ErrorKind::Interrupted.into()
        } else {
            error
        });
    }
    let process = info.hProcess;
    if process.is_null() {
        return Err(io::ErrorKind::NotFound.into());
    }
    // SAFETY: the process's handle is open until closed below.
    unsafe { WaitForSingleObject(process, INFINITE) };
    let mut code = 0u32;
    // SAFETY: as above; the exit code's place lives through the call.
    let read = match unsafe { GetExitCodeProcess(process, &raw mut code) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(code),
    };
    // SAFETY: the handle ShellExecuteExW gave, closed once.
    unsafe { CloseHandle(process) };
    read
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_systems_folder_holds_the_registrys_program() {
        assert!(system_folder().unwrap().join("reg.exe").is_file());
    }
}
