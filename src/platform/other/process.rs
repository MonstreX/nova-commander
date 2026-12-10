//! The stubs of processes and the console.

use std::io;
use std::path::PathBuf;
use std::process::Command;

use super::unsupported;
use crate::platform::process::ShellKind;

/// A placeholder: no shell is offered here until the port.
pub const DEFAULT_SHELL: ShellKind = ShellKind::Cmd;

pub fn shells() -> &'static [ShellKind] {
    &[]
}

pub fn git_bash() -> Option<std::path::PathBuf> {
    None
}

pub fn console_code_pages() -> Option<(u32, u32)> {
    None
}

pub fn set_console_code_pages(_input: u32, _output: u32) -> bool {
    false
}

pub fn console_cursor_column() -> Option<u16> {
    None
}

pub fn console_rows_below_cursor() -> Option<u16> {
    None
}

pub fn console_cursor_size() -> Option<u32> {
    None
}

pub fn set_console_cursor_size(_percent: u32) -> std::io::Result<()> {
    Ok(())
}

/// No task list here until the port.
pub fn task_windows() -> io::Result<Vec<crate::platform::process::TaskWindow>> {
    unsupported()
}

pub fn process_image(_pid: u32) -> String {
    String::new()
}

pub fn terminate_process(_pid: u32) -> io::Result<()> {
    unsupported()
}

pub fn switch_to_window(_window: usize) {}

/// No console window of the system's here.
pub fn console_window() -> usize {
    0
}

/// Alt+F9: no window of the system's to maximize here.
pub fn toggle_console_maximized() {}

/// The system cannot tell which terminal shows the program here (WSL in Windows Terminal draws its
/// pixels too).
pub fn shown_by_windows_terminal() -> Option<bool> {
    None
}

/// No classic console to put a window of pixels over (a terminal draws sixel or kitty's, or cells).
pub fn console_picture_cell() -> Option<(u16, u16)> {
    None
}

/// Nothing to show a picture in over the terminal.
pub fn show_console_picture(
    _at: (u16, u16),
    _cells: (u16, u16),
    _size: (u32, u32),
    _bgra: Vec<u8>,
) {
}

/// Nothing shown to take away.
pub fn hide_console_picture() {}

/// No window of the program's own over the monitor here (U10d; Linux's: ADR-0039): the plugin's full
/// screen hides its title line only.
#[cfg(not(target_os = "linux"))]
pub fn screen_pixels() -> Option<(u32, u32)> {
    None
}

/// Nothing to show a picture over the monitor in.
#[cfg(not(target_os = "linux"))]
pub fn show_screen_picture(_size: (u32, u32), _bgra: Vec<u8>) {}

/// Nothing shown to take away.
#[cfg(not(target_os = "linux"))]
pub fn hide_screen_picture() {}

/// A terminal's title cannot be read back (xterm's query is off almost everywhere): it is kept on the
/// terminal's own stack instead (`remember_title`).
pub fn console_title() -> Option<String> {
    None
}

/// The terminal's title put on its title stack (xterm's `CSI 22 ; 0 t`, kept by VTE, kitty, Windows
/// Terminal), to come back at the end (review of the Linux implementation E15).
pub fn remember_title() {
    let _ = write_to_terminal(b"\x1b[22;0t");
}

/// The title [`remember_title`] kept, back (`CSI 23 ; 0 t`).
pub fn put_back_title() {
    let _ = write_to_terminal(b"\x1b[23;0t");
}

fn write_to_terminal(bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut out = io::stdout().lock();
    out.write_all(bytes)?;
    out.flush()
}

pub fn survive_ctrl_break() {}

#[cfg(not(target_os = "linux"))]
pub fn reopen_in_plain_console() -> bool {
    false
}

pub fn console_colors() -> Option<[(u8, u8, u8); 16]> {
    None
}

/// `sh` keeps `$VAR` names apart by case.
pub const VARIABLE_NAMES_DIFFER_BY_CASE: bool = true;

/// `/d` is a folder on Unix.
pub const CD_TAKES_DRIVE_SWITCH: bool = false;

pub const INTERPRETER_FOLDER_REFUSAL: &str = "The command interpreter cannot run commands here.";

pub fn flash_console_window() {}

/// Started beside the program, never on its terminal (review of the Linux implementation B4: Shift+Enter's
/// runner printed its `dir>line` and its Ctrl+C note over the panels): no standard streams, a process
/// group of its own. What it starts goes to a terminal window of its own.
pub fn without_console(command: &mut Command) -> &mut Command {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
}

/// A thread's call is not broken on Unix (review E15, recorded): a call on a hard-mounted file system
/// that does not answer waits in the kernel past every signal but SIGKILL, and `std` reads again after
/// an interrupted one; the thread is let go, and the readings left hung on one file system are bounded
/// (`jobs::disk_threads`, per mount since review B1).
pub fn break_thread_io<T>(_thread: &std::thread::JoinHandle<T>) {}

pub fn pass_ctrl_c_to_children() -> io::Result<()> {
    unsupported()
}

/// The port reads the environment again from the login's files; until then nothing changes.
pub fn take_environment_change() -> bool {
    false
}

pub fn system_environment() -> Vec<(String, String)> {
    Vec::new()
}

pub fn system_folder() -> PathBuf {
    PathBuf::from("/")
}
