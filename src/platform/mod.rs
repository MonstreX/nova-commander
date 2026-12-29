//! The OS layer (ADR-0004 §1, ADR-0012 §2): everything that depends on the operating system, split by
//! subsystem. Every public type is the same on every OS; the implementation is chosen at compile time:
//! `windows`; `linux` as far as the port has got (S7), the rest of it the stubs answering
//! "unsupported" (`other`, also every other system's), so the interface stays portable
//! (`cargo check --target x86_64-unknown-linux-gnu --all-targets`). This is the only module with
//! `unsafe` (CG-RS-002) and with `cfg(windows)`.

pub mod clipboard;
pub mod elevation;
pub mod files;
pub mod input;
pub mod libraries;
pub mod locale;
pub mod net;
pub mod places;
pub mod process;
pub mod program;
pub mod system;
pub mod user_console;
pub mod volumes;

mod date_text;
/// A terminal's input as the console's records: Linux reads it; tested everywhere.
#[cfg(any(target_os = "linux", test))]
mod tty;

#[cfg(not(any(windows, target_os = "linux")))]
compile_error!("Nova Commander builds for Windows and Linux (ADR-0032)");

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod other;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
use windows as os;

/// The text a console's cell is written with for the cell's `symbol` where the console would give it
/// more cells than one: Windows' console, a letter and its combining marks (the letter composed). None:
/// written as it is (the port's terminals put a letter's marks over it themselves).
#[cfg(windows)]
pub use windows::console_cell;

/// The port's terminals write a letter and its marks in one cell: every cell as it is.
#[cfg(not(windows))]
pub fn console_cell(_symbol: &str) -> Option<String> {
    None
}

/// The system's line break: a new file's, the clipboard's lists', the program's own text files' (R7
/// review E10). Windows' `\r\n`; the port's `\n`.
#[cfg(windows)]
pub const LINE_BREAK: &str = "\r\n";
#[cfg(not(windows))]
pub const LINE_BREAK: &str = "\n";
