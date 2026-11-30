//! 7-Zip's texts as its library holds them (ADR-0022 addendum S7.5e): `wchar_t` - UTF-16 on Windows,
//! UTF-32 on Unix - and `BSTR`, Windows' own (`SysAllocString`) or, on Unix, 7-Zip's `MyWindows.cpp`
//! layout: the text's byte length as a `UInt32` before it, `malloc` and `free`, so the library and the
//! plugin free each other's.

/// One `wchar_t` of the library's.
#[cfg(windows)]
pub(super) type Wide = u16;
/// One `wchar_t` of the library's.
#[cfg(not(windows))]
pub(super) type Wide = u32;

/// A `BSTR`: its text's first `wchar_t`, the length before it.
pub(super) type Bstr = *mut Wide;

/// `text` as the library's characters, no end.
pub(super) fn wide(text: &str) -> Vec<Wide> {
    #[cfg(windows)]
    return text.encode_utf16().collect();
    #[cfg(not(windows))]
    return text.chars().map(u32::from).collect();
}

/// `text` as the library's characters with its NUL end.
pub(super) fn wide_z(text: &str) -> Vec<Wide> {
    let mut units = wide(text);
    units.push(0);
    units
}

/// The library's characters as text (a unit that is no character replaced).
pub(super) fn text_of(units: &[Wide]) -> String {
    #[cfg(windows)]
    return String::from_utf16_lossy(units);
    #[cfg(not(windows))]
    return units
        .iter()
        .map(|&unit| char::from_u32(unit).unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
}

/// A NUL-terminated text of the library's.
///
/// # Safety
/// `text` must point at a NUL-terminated `wchar_t` string.
pub(super) unsafe fn wide_text(text: *const Wide) -> String {
    // SAFETY: the caller's: the units up to the NUL are readable.
    unsafe {
        let length = (0..).take_while(|&at| *text.add(at) != 0).count();
        text_of(std::slice::from_raw_parts(text, length))
    }
}

/// A new `BSTR` of `text` (null when there is no memory); the library or [`free`] frees it.
pub(super) fn new_bstr(text: &str) -> Bstr {
    let units = wide(text);
    // SAFETY: `units` is read whole; the end is added.
    unsafe { alloc(&units) }
}

/// The bytes a `BSTR` holds (its byte length's), none for null.
pub(super) fn bstr_bytes(text: Bstr) -> Vec<u8> {
    if text.is_null() {
        return Vec::new();
    }
    // SAFETY: a live `BSTR`: its byte length is stored before it, its bytes follow.
    unsafe {
        let length = byte_length(text) as usize;
        std::slice::from_raw_parts(text.cast::<u8>(), length).to_vec()
    }
}

/// The text a `BSTR` holds.
pub(super) fn bstr_text(text: Bstr) -> String {
    let bytes = bstr_bytes(text);
    let size = size_of::<Wide>();
    let units: Vec<Wide> = bytes.chunks_exact(size).map(system::unit).collect();
    text_of(&units)
}

/// A `BSTR` the library gave, read and freed.
pub(super) fn take_bstr(text: Bstr) -> Option<String> {
    if text.is_null() {
        return None;
    }
    let read = bstr_text(text);
    // SAFETY: the library's `BSTR`, now the caller's; freed once.
    unsafe { free(text) };
    Some(read)
}

#[cfg(windows)]
mod system {
    use super::{Bstr, Wide};
    use windows_sys::Win32::Foundation::{SysAllocStringLen, SysFreeString, SysStringByteLen};

    /// One `wchar_t` from its bytes as memory holds them.
    pub fn unit(bytes: &[u8]) -> Wide {
        u16::from_ne_bytes([bytes[0], bytes[1]])
    }

    /// # Safety
    /// `units` is read whole.
    pub unsafe fn alloc(units: &[Wide]) -> Bstr {
        let length = u32::try_from(units.len()).unwrap_or(u32::MAX);
        // SAFETY: `length` units of `units` are read; the system adds the end.
        unsafe { SysAllocStringLen(units.as_ptr(), length).cast_mut() }
    }

    /// # Safety
    /// `text` must be a live `BSTR`.
    pub unsafe fn byte_length(text: Bstr) -> u32 {
        // SAFETY: the caller's.
        unsafe { SysStringByteLen(text) }
    }

    /// # Safety
    /// `text` must be null or a `BSTR` not freed yet.
    pub unsafe fn free(text: Bstr) {
        // SAFETY: the caller's.
        unsafe { SysFreeString(text) };
    }
}

#[cfg(not(windows))]
mod system {
    use super::{Bstr, Wide};

    /// The byte length's place before the text (7-Zip's `CBstrSizeType`).
    type Size = u32;

    /// One `wchar_t` from its bytes as memory holds them.
    pub fn unit(bytes: &[u8]) -> Wide {
        u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    /// # Safety
    /// `units` is read whole.
    pub unsafe fn alloc(units: &[Wide]) -> Bstr {
        let Some(bytes) = (units.len())
            .checked_mul(size_of::<Wide>())
            .filter(|&bytes| u32::try_from(bytes).is_ok())
        else {
            return std::ptr::null_mut();
        };
        let whole = size_of::<Size>() + bytes + size_of::<Wide>();
        // SAFETY: a new block of `whole` bytes, checked below; `malloc` aligns it for any type.
        let block = unsafe { libc::malloc(whole) }.cast::<u8>();
        if block.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: the block holds the length, the units and the end, in that order.
        unsafe {
            block.cast::<Size>().write(bytes as Size);
            let text = block.add(size_of::<Size>()).cast::<Wide>();
            std::ptr::copy_nonoverlapping(units.as_ptr(), text, units.len());
            text.add(units.len()).write(0);
            text
        }
    }

    /// # Safety
    /// `text` must be a live `BSTR`.
    pub unsafe fn byte_length(text: Bstr) -> u32 {
        // SAFETY: the caller's: its length is stored just before it.
        unsafe { text.cast::<Size>().sub(1).read() }
    }

    /// # Safety
    /// `text` must be null or a `BSTR` not freed yet.
    pub unsafe fn free(text: Bstr) {
        if !text.is_null() {
            // SAFETY: the caller's: its block starts at its length, `malloc`'s.
            unsafe { libc::free(text.cast::<Size>().sub(1).cast()) };
        }
    }
}

pub(super) use system::{alloc, byte_length, free};

#[cfg(test)]
#[path = "sevenzip_wide_tests.rs"]
mod tests;
