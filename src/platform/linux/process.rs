//! Processes on Linux (S7.3): the command line runs in one shell kept for the program's life, as far2l
//! runs it (`terminal::back_shell`); a program is what far2l's `ExecClassifier` takes for one; the
//! prompt is far2l's.
//! What starts beside the program (Shift+Enter, a document) goes as far2l's `open.sh` sends it: a
//! program or a line into a terminal window of its own, anything else to `xdg-open`.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::platform::files::Attributes;
use crate::platform::process::{ExecuteFailure, ExecuteSource, Execution, ProgramStart};

/// The POSIX shells the guest can be: the user's `$SHELL` first, then those of `/etc/shells` that are
/// there (none that refuses logins), each once; with neither, `/bin/sh` (review of the Linux
/// implementation E8: the default shell was Windows' cmd then).
pub fn posix_shells() -> Vec<PathBuf> {
    let listed = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    posix_shells_of(std::env::var_os("SHELL").map(PathBuf::from), &listed)
        .into_iter()
        .filter(|shell| shell.is_file())
        .collect()
}

/// [`posix_shells`] of the login shell and the text of `/etc/shells`, before looking at the disk.
fn posix_shells_of(login: Option<PathBuf>, listed: &str) -> Vec<PathBuf> {
    let mut shells: Vec<PathBuf> = Vec::new();
    let named = (listed.lines().map(str::trim))
        .filter(|line| line.starts_with('/'))
        .map(PathBuf::from);
    for shell in login.into_iter().chain(named) {
        let refuses = ["nologin", "false"]
            .iter()
            .any(|name| shell.file_name().is_some_and(|file| file == *name));
        if !refuses && !shells.contains(&shell) {
            shells.push(shell);
        }
    }
    if shells.is_empty() {
        shells.push(PathBuf::from("/bin/sh"));
    }
    shells
}

/// The programs along `path` whose names begin with `start` (as typed: names differ by case), each
/// once, in order.
pub fn completion_programs(start: &str, path: &std::ffi::OsStr) -> Vec<String> {
    let mut names = Vec::new();
    for folder in std::env::split_paths(path) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(start) && is_runnable(&entry.path()) {
                names.push(name);
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

/// `$NAME` of the variables whose form begins with `start` (`$` typed first).
pub fn completion_variables(start: &str, names: &[String]) -> Vec<String> {
    if !start.starts_with('$') {
        return Vec::new();
    }
    let mut found: Vec<String> = (names.iter().map(|name| format!("${name}")))
        .filter(|name| name.starts_with(start))
        .collect();
    found.sort();
    found
}

/// Starts `request` beside the program, not waited for (Shift+Enter): the back shell runs the rest.
/// With the administrator's rights nothing starts (far2l's `sudo` for a command typed; recorded in
/// docs/tech-debt.md).
pub fn execute(request: &Execution) -> Result<i32, ExecuteFailure> {
    let unsupported = |what: &str| ExecuteFailure::CannotExecute {
        interpreter: false,
        error: io::Error::new(io::ErrorKind::Unsupported, what.to_string()),
    };
    if request.run_as {
        return Err(unsupported(
            "running with privileges elevation is not available here yet",
        ));
    }
    if !request.no_wait {
        return Err(unsupported("the command line runs in its shell here"));
    }
    let command = match request.source {
        ExecuteSource::File(path) if !is_program_file(path) => opener(path),
        ExecuteSource::File(path) => in_terminal(&[path.as_os_str()]),
        ExecuteSource::Line(line) => in_terminal(&["sh".as_ref(), "-c".as_ref(), line.as_ref()]),
    };
    let mut command = command;
    command.current_dir(request.dir);
    start_apart(command)
        .map(|()| 0)
        .map_err(|error| ExecuteFailure::CannotExecute {
            interpreter: false,
            error,
        })
}

/// A file with an execute bit that is no folder.
pub(super) fn is_runnable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// far2l's `EXEC_TERM`: the desktop's terminal (`x-terminal-emulator`) in a desktop session, xterm
/// otherwise, running `words` (`-e`).
fn in_terminal(words: &[&std::ffi::OsStr]) -> Command {
    let alternative = Path::new("/etc/alternatives/x-terminal-emulator");
    let terminal = if std::env::var_os("DESKTOP_SESSION").is_some() && alternative.exists() {
        alternative.as_os_str()
    } else {
        "xterm".as_ref()
    };
    let mut command = Command::new(terminal);
    command.arg("-e").args(words);
    command
}

/// The desktop's own program for `path` (far2l's `xdg-open`).
fn opener(path: &Path) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(path);
    command
}

/// `command` in a process group of its own (Ctrl+C here does not reach it), its output nowhere; waited
/// for on a thread, so no finished process is left behind.
fn start_apart(mut command: Command) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = command.spawn()?;
    std::thread::Builder::new()
        .name("started apart".to_string())
        .spawn(move || child.wait())?;
    Ok(())
}

/// A document or folder with the desktop's program for it (far2l's `open.sh other` / `dir`).
pub fn open_with_association(path: &Path) -> io::Result<()> {
    start_apart(opener(path))
}

/// A URL with the desktop's program for it (the help's links): `xdg-open`.
pub fn open_url(url: &str) -> io::Result<()> {
    let mut command = Command::new("xdg-open");
    command.arg(url);
    start_apart(command)
}

/// The runner's own variables gone before its command starts.
pub fn forget_variables(names: &[&str]) {
    for name in names {
        // SAFETY: called by the runner before it starts anything, while it has one thread.
        unsafe { std::env::remove_var(name) };
    }
}

/// far2l's model: every command line is a line of the user's shell, which keeps its state.
pub const COMMANDS_IN_SHELL: bool = true;

/// far2l's prompt `$p$# `: `#` for root, `$` for others, then a space.
pub fn prompt_mark() -> &'static str {
    if rustix::process::geteuid().is_root() {
        "# "
    } else {
        "$ "
    }
}

/// The file `path` is a program started as it is when far2l's `ExecClassifier` takes it for one
/// ([`is_program_file`]); a folder never is.
pub fn program_start(path: &Path, attributes: Attributes) -> Option<ProgramStart> {
    (!attributes.is_directory() && is_program_file(path)).then_some(ProgramStart::File)
}

/// far2l's `ExecClassifier` (`execute.cpp`; review of the Linux implementation D1): a regular file with
/// an execute bit that is an ELF or Mach-O program or a `#!` script, or with none of those marks one
/// without an extension or a `.sh`, `.pl`, `.py` one. On `/mnt/c`, FAT, NTFS or SMB every file has the
/// bits: Enter on a `.txt` there must open it, not run its lines in the shell.
fn is_program_file(path: &Path) -> bool {
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return false;
    }
    let mut start = [0u8; 8];
    let Ok(read) = std::fs::File::open(path).and_then(|mut file| file.read(&mut start)) else {
        return false;
    };
    is_program_start(&start[..read]) || runs_by_extension(path)
}

/// The first bytes of an ELF program, a Mach-O one (thin or universal, either byte order) or a script.
fn is_program_start(start: &[u8]) -> bool {
    const MARKS: [&[u8]; 7] = [
        b"\x7fELF",
        b"\xCE\xFA\xED\xFE",
        b"\xCF\xFA\xED\xFE",
        b"\xFE\xED\xFA\xCE",
        b"\xFE\xED\xFA\xCF",
        b"\xCA\xFE\xBA\xBE",
        b"\xBE\xBA\xFE\xCA",
    ];
    (start.len() > 4 && MARKS.iter().any(|mark| start.starts_with(mark)))
        || (start.len() > 2 && start.starts_with(b"#!"))
}

/// far2l's `IsExecutableByExtension`: no extension (a script, it assumes), `.sh`, or `.pl` / `.py` in any
/// case.
fn runs_by_extension(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let name = path.file_name().map_or(&[][..], |name| name.as_bytes());
    match name.iter().rposition(|&byte| byte == b'.') {
        None => true,
        Some(dot) => {
            let extension = &name[dot..];
            extension == b".sh"
                || extension.eq_ignore_ascii_case(b".pl")
                || extension.eq_ignore_ascii_case(b".py")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_login_shell_comes_first_and_each_shell_once() {
        let listed =
            "# /etc/shells\n/bin/sh\n/bin/bash\n/usr/bin/bash\n/bin/bash\n/usr/sbin/nologin\n";
        let shells = posix_shells_of(Some(PathBuf::from("/bin/bash")), listed);
        let expected = ["/bin/bash", "/bin/sh", "/usr/bin/bash"].map(PathBuf::from);
        assert_eq!(shells, expected);
        assert_eq!(
            posix_shells_of(None, ""),
            [PathBuf::from("/bin/sh")],
            "none named"
        );
    }

    #[test]
    fn programs_are_completed_from_the_path_by_their_execute_bit() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        for (name, mode) in [("nc-run", 0o755), ("nc-data", 0o644), ("Nc-other", 0o755)] {
            let file = temp.path().join(name);
            std::fs::write(&file, "").unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        std::fs::create_dir(temp.path().join("nc-folder")).unwrap();
        let path = std::env::join_paths([temp.path(), temp.path()]).unwrap();
        assert_eq!(completion_programs("nc-", &path), ["nc-run"]);
    }

    #[test]
    fn variables_are_completed_after_a_dollar() {
        let names = ["HOME", "HOSTNAME", "PATH"].map(String::from);
        assert_eq!(completion_variables("$HO", &names), ["$HOME", "$HOSTNAME"]);
        assert!(completion_variables("HO", &names).is_empty());
    }

    /// Review of the Linux implementation D1: far2l's `ExecClassifier` - the execute bit alone (every
    /// file on `/mnt/c` has it) makes no program of a text or an archive.
    #[test]
    fn a_program_is_what_far2l_takes_for_one() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let make = |name: &str, bytes: &[u8], mode: u32| {
            let path = temp.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            path
        };
        let file = Attributes::from_mode(0o100_755, false, false, false);
        let start = |path: &Path| program_start(path, file);
        let program = Some(ProgramStart::File);
        assert_eq!(
            start(&make("tool.bin", b"\x7fELF\x02\x01\x01", 0o755)),
            program,
            "ELF"
        );
        assert_eq!(
            start(&make("app.dylib", b"\xCF\xFA\xED\xFE\x07", 0o755)),
            program,
            "Mach-O"
        );
        assert_eq!(
            start(&make("run.txt", b"#!/bin/sh\n", 0o744)),
            program,
            "a script"
        );
        assert_eq!(
            start(&make("notes.txt", b"rm -rf x\n", 0o777)),
            None,
            "a text"
        );
        assert_eq!(
            start(&make("pack.zip", b"PK\x03\x04 data", 0o777)),
            None,
            "an archive"
        );
        assert_eq!(
            start(&make("build", b"make all\n", 0o755)),
            program,
            "no extension"
        );
        assert_eq!(start(&make("go.sh", b"echo\n", 0o755)), program);
        assert_eq!(start(&make("go.PY", b"print()\n", 0o755)), program);
        assert_eq!(
            start(&make("go.SH", b"echo\n", 0o755)),
            None,
            "far2l: .sh in its case only"
        );
        assert_eq!(
            start(&make("elf.o", b"\x7fELF\x02\x01", 0o644)),
            None,
            "no execute bit"
        );
        assert_eq!(start(&temp.path().join("gone")), None);
        let folder = Attributes::from_mode(0o040_755, false, true, false);
        assert_eq!(program_start(temp.path(), folder), None);
    }

    #[test]
    fn the_prompt_ends_as_far2ls() {
        assert!(["$ ", "# "].contains(&prompt_mark()));
    }
}
