//! The plugin's library kept loaded on Unix, as `GET_MODULE_HANDLE_EX_FLAG_PIN` does on Windows
//! (`waited`): a thread that never ends (a library's own, waiting for the USB bus) must never wake in
//! code let go.

/// The library this code is in kept loaded until the process ends; false when the system refused.
pub fn keep_library_loaded() -> bool {
    let inside = keep_library_loaded as *const ();
    // SAFETY: `Dl_info` is plain data (pointers) for which all zeroes is a valid value.
    let mut place: libc::Dl_info = unsafe { std::mem::zeroed() };
    // SAFETY: the address is this function's; the answer goes to a local.
    if unsafe { libc::dladdr(inside.cast(), &raw mut place) } == 0 || place.dli_fname.is_null() {
        return false;
    }
    let flags = libc::RTLD_LAZY | libc::RTLD_NOLOAD | libc::RTLD_NODELETE;
    // SAFETY: the name is the loader's own of a library it has loaded; with `RTLD_NOLOAD` nothing is
    // loaded, and the handle is never closed.
    let kept = unsafe { libc::dlopen(place.dli_fname, flags) };
    !kept.is_null()
}

#[cfg(test)]
mod tests {
    /// In the test's program itself the loader may know it by no name it finds again: the call is safe
    /// either way. In a plugin's library it is kept (the stands on Linux).
    #[test]
    fn asking_twice_gives_one_answer() {
        assert_eq!(super::keep_library_loaded(), super::keep_library_loaded());
    }
}
