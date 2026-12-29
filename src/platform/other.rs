//! The interface's plain answers Linux takes as they are (ADR-0012 §2, ADR-0032): what `std` does the
//! same on every Unix (a link's target, "hidden" as a leading dot), and an empty value or "unsupported"
//! for what Windows has and Linux has not (the console's own window, the Recycle Bin's Windows parts, a
//! properties window). Linux takes these whole and puts its own in place of the ones it implements
//! (`platform/linux`). The program builds for Windows and Linux only (`platform/mod.rs`).

use std::io;

/// What a stub answers for a call it cannot make.
fn unsupported<T>() -> io::Result<T> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "not available on this system",
    ))
}

// Each subsystem's stubs.
mod files;
mod input;
mod process;
mod properties;
mod text;
mod user_console;
mod volumes;
pub use files::*;
pub use input::*;
pub use process::*;
pub use properties::*;
pub use text::*;
pub use user_console::*;
pub use volumes::*;
