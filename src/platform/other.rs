//! Every OS but Windows until the port (ADR-0012 §2): the same interface as `windows`, each call
//! answering "unsupported" or an empty value. Not an implementation - only the proof that the interface
//! stays portable (`cargo check --target x86_64-unknown-linux-gnu --all-targets`). What `std` already
//! does the same everywhere (a link's target, "hidden" as a leading dot) is done here already. Linux
//! takes these whole and puts its own in place of the ones it has ported (`platform/linux`); those
//! stubs are in `replaced`, left out there.

use std::io;

/// What a stub answers for a call it cannot make.
fn unsupported<T>() -> io::Result<T> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "not available on this system yet",
    ))
}

// Each subsystem's stubs.
#[cfg(not(target_os = "linux"))]
mod clipboard;
#[cfg(not(target_os = "linux"))]
mod code_pages;
mod files;
#[cfg(not(target_os = "linux"))]
mod helper;
mod input;
#[cfg(not(target_os = "linux"))]
mod libraries;
#[cfg(not(target_os = "linux"))]
mod net;
mod process;
mod properties;
#[cfg(not(target_os = "linux"))]
mod replaced;
mod text;
mod volumes;
#[cfg(not(target_os = "linux"))]
pub use clipboard::*;
#[cfg(not(target_os = "linux"))]
pub use code_pages::*;
pub use files::*;
#[cfg(not(target_os = "linux"))]
pub use helper::*;
pub use input::*;
#[cfg(not(target_os = "linux"))]
pub use libraries::Library;
#[cfg(not(target_os = "linux"))]
pub use net::http_get;
pub use process::*;
pub use properties::*;
#[cfg(not(target_os = "linux"))]
pub use replaced::*;
pub use text::*;
pub use volumes::*;
