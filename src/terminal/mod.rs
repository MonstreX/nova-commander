//! Command execution (ADR-0006, ADR-0044): the user screen - on Windows the program's own console, given
//! to each command as FAR gives it; on Linux a shell in a pseudo terminal, as far2l's - and the
//! program's environment changes. This module has no UI dependencies; the UI renders the screens itself.

mod back_shell;
mod builtin;
mod console_session;
mod environment;
pub mod mouse;
mod order;
mod pager;
mod pty;
#[cfg(test)]
mod runner;
mod shell_view;
mod start;
mod typed_line;
mod user_screen;

pub use builtin::{Builtin, parse as parse_builtin};
pub use environment::{Environment, HOME_VARIABLE};
pub use order::{Order, Work};
pub use shell_view::ShellView;
pub use start::{StartMode, shown_line, start_beside};
pub use typed_line::{TypedLine, prepare_line};
pub use user_screen::{ScreenView, UserScreen};

/// Renames `from` to `to`, trying again for up to 2 s: Windows releases the folder of a process that
/// has just exited a moment after its exit is reported.
#[cfg(test)]
pub fn rename_soon(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match std::fs::rename(from, to) {
            Err(_) if std::time::Instant::now() < deadline => std::thread::yield_now(),
            result => return result,
        }
    }
}
