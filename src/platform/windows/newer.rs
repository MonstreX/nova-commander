//! The system's functions newer than Windows 7, the oldest one the program runs on (ADR-0044): looked up
//! at run time, as FAR's `platform.imports.hpp`, each with what to do without it. Linked statically, one
//! of them keeps the program from starting at all on a system that lacks it.

use std::sync::OnceLock;

use windows_sys::Win32::Foundation::FARPROC;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT;
use windows_sys::Win32::UI::WindowsAndMessaging::SetProcessDPIAware;
use windows_sys::core::{PCSTR, PCWSTR, s, w};

/// The function `name` of `module`, a library every process has loaded.
fn function(module: PCWSTR, name: PCSTR) -> FARPROC {
    // SAFETY: both are NUL-terminated literals; the module is never unloaded.
    unsafe {
        let module = GetModuleHandleW(module);
        if module.is_null() {
            return None;
        }
        GetProcAddress(module, name)
    }
}

/// `SetThreadDpiAwarenessContext` (Windows 10 1607): the thread's awareness before; null when it was not
/// changed, as on a system without the function, where every window has the process's awareness.
pub(super) fn set_thread_dpi_awareness(context: DPI_AWARENESS_CONTEXT) -> DPI_AWARENESS_CONTEXT {
    type Set = unsafe extern "system" fn(DPI_AWARENESS_CONTEXT) -> DPI_AWARENESS_CONTEXT;
    static SET: OnceLock<Option<Set>> = OnceLock::new();
    let set = SET.get_or_init(|| {
        let found = function(w!("user32.dll"), s!("SetThreadDpiAwarenessContext"))?;
        // SAFETY: the function's documented signature.
        Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Set>(found) })
    });
    // SAFETY: the context is one of the system's constants or what the function gave before.
    set.map_or(std::ptr::null_mut(), |set| unsafe { set(context) })
}

/// The windows of the process in the display's own pixels where a thread cannot ask for them
/// ([`set_thread_dpi_awareness`]): else the picture over the console, whose cells are told in those
/// pixels, is misplaced on a display scaled up. Before the first window.
pub fn use_display_pixels() {
    if function(w!("user32.dll"), s!("SetThreadDpiAwarenessContext")).is_none() {
        // SAFETY: no arguments; refused, the windows stay as they were.
        unsafe { SetProcessDPIAware() };
    }
}

/// The system's build number, as it is and not as the manifest has it told; 0: not known.
pub(super) fn system_build() -> u32 {
    type Get = unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32;
    static BUILD: OnceLock<u32> = OnceLock::new();
    *BUILD.get_or_init(|| {
        let Some(found) = function(w!("ntdll.dll"), s!("RtlGetVersion")) else {
            return 0;
        };
        // SAFETY: the function's documented signature.
        let get =
            unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Get>(found) };
        let mut version = OSVERSIONINFOW {
            dwOSVersionInfoSize: u32::try_from(size_of::<OSVERSIONINFOW>()).unwrap_or(0),
            ..OSVERSIONINFOW::default()
        };
        // SAFETY: a live local of the size it says.
        let status = unsafe { get(&raw mut version) };
        if status == 0 {
            version.dwBuildNumber
        } else {
            0
        }
    })
}

/// Whether `LoadLibraryExW` takes the `LOAD_LIBRARY_SEARCH_*` flags: Windows 8, or 7 with the update
/// KB2533623, told by the function that came with them (as its documentation says to).
pub(super) fn has_search_flags() -> bool {
    function(w!("kernel32.dll"), s!("AddDllDirectory")).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2;

    #[test]
    fn a_function_is_found_and_a_missing_one_or_a_missing_library_is_none() {
        assert!(function(w!("kernel32.dll"), s!("GetTickCount")).is_some());
        assert!(function(w!("kernel32.dll"), s!("NoSuchFunctionHere")).is_none());
        assert!(function(w!("no-such-library.dll"), s!("GetTickCount")).is_none());
    }

    #[test]
    fn the_system_s_build_is_told() {
        assert!(system_build() >= 7600, "Windows 7's: {}", system_build());
    }

    #[test]
    fn the_thread_s_awareness_is_set_where_the_system_can_and_put_back() {
        let before = set_thread_dpi_awareness(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let known = function(w!("user32.dll"), s!("SetThreadDpiAwarenessContext")).is_some();
        assert_eq!(!before.is_null(), known);
        if known {
            assert!(!set_thread_dpi_awareness(before).is_null());
        }
    }
}
