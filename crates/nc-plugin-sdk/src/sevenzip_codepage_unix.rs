//! arclite's code page patch off Windows: none (ADR-0022 addendum S7.5e). far2l's `Patch7zCP` replaces
//! `7z.so`'s own C++ function that names a zip's items (`CItem::GetUnicodeString`, found by its mangled
//! name and rewritten in place), which holds only for the builds it was written against; the library
//! names them as it does itself (UTF-8 when the archive says so, else by the locale).

/// Nothing to change: no import of the library's is replaced.
#[derive(Debug)]
pub(super) struct Patched;

/// The configuration's pages are not answered: the library is never patched.
pub(super) fn set(_oem: u32, _ansi: u32) -> bool {
    false
}

/// No import is changed.
///
/// # Safety
/// Nothing is touched.
pub(super) unsafe fn patch(_module: *mut std::ffi::c_void) -> Vec<Patched> {
    Vec::new()
}

/// # Safety
/// Nothing is touched.
pub(super) unsafe fn restore(_patched: &[Patched]) {}
