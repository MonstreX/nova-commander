//! Processes and the console: the command interpreter, how a line is
//! passed to it and what it knows (its own commands, how it finds a program, its variables, its
//! aliases), programs and documents, the console window this process lives in.

use std::io;
use std::path::Path;

pub use super::os::{
    CD_TAKES_DRIVE_SWITCH, COMMANDS_IN_SHELL, VARIABLE_NAMES_DIFFER_BY_CASE, break_thread_io,
    completion_programs, completion_variables, console_code_pages, console_colors,
    console_cursor_size, console_picture_cell, console_title, console_window, end_process, execute,
    expand_alias, expand_variables, flash_console_window, hide_console_picture,
    hide_screen_picture, open_url, open_with_association, process_alive, process_folder,
    process_image, processes, program_start, prompt_mark, put_back_title, remember_title,
    reopen_in_plain_console, screen_pixels, set_console_code_pages, set_console_colors,
    set_console_cursor_size, set_console_title, show_console_picture, show_screen_picture,
    shown_by_windows_terminal, survive_ctrl_break, switch_to_window, system_environment,
    system_folder, take_environment_change, task_windows, terminate_process,
    toggle_console_maximized, use_display_pixels,
};

#[cfg(test)]
pub use super::os::forget_variables;

/// The sign the command interpreter's variables are written with: cmd's `%NAME%`, the POSIX shells'
/// `$NAME`.
pub const VARIABLE_SIGN: char = if cfg!(windows) { '%' } else { '$' };

/// The command line's prompt when the user sets none: FAR's, far2l's.
pub const PROMPT_FORMAT: &str = if cfg!(windows) { "$p$g" } else { "$p$# " };

/// The prompt's codes and its cut are far2l's, which has some under the letters of FAR's others.
pub const PROMPT_AS_FAR2L: bool = cfg!(unix);

/// Whether a name given to the command interpreter is escaped character by character (far2l's
/// `EscapeSpace` for the POSIX shells: [`escaped_word`]) rather than put in double quotes where it needs
/// them (FAR's `QuoteSpace` for cmd).
pub const NAMES_ESCAPED: bool = cfg!(unix);

/// `text` as one word of a POSIX shell that means nothing but itself (review of the Linux implementation
/// C5): far2l's `EscapeSpace` - a backslash before each character its `QuotedSymbols` holds - and before
/// the others that still mean something (`<`, `>`, `#`, `~`, `=`, `%`, a space of any kind); empty, `''`.
/// A control character (a line break) cannot be escaped so: such a text goes whole in single quotes.
/// `keep` is left as it is (a `$` that names a variable).
pub fn escaped_word(text: &str, keep: Option<char>) -> String {
    if text.is_empty() {
        return "''".to_string();
    }
    if text.chars().any(char::is_control) {
        return format!("'{}'", text.replace('\'', "'\\''"));
    }
    let plain = |ch: char| {
        Some(ch) == keep
            || ch.is_alphanumeric()
            || "-_./+:@,".contains(ch)
            || !(ch.is_ascii() || ch.is_whitespace())
    };
    let mut word = String::with_capacity(text.len());
    for ch in text.chars() {
        if !plain(ch) {
            word.push('\\');
        }
        word.push(ch);
    }
    word
}

/// far2l's `$U` and `$N`: the user's and the computer's names (FAR has no such codes).
pub fn prompt_user() -> String {
    std::env::var("USER").unwrap_or_default()
}

pub fn prompt_host() -> String {
    #[cfg(unix)]
    {
        let system = rustix::system::uname();
        system.nodename().to_string_lossy().into_owned()
    }
    #[cfg(not(unix))]
    {
        String::new()
    }
}

/// A folder as the prompt shows it: far2l's `$p` writes the home folder as `~` (review of the Linux
/// implementation D9; only a whole name of it, not `/home/me2` for `/home/me`); FAR's whole path on
/// Windows.
pub fn prompt_path(dir: &str) -> std::borrow::Cow<'_, str> {
    let home = std::env::var("HOME").ok().filter(|_| cfg!(unix));
    match home {
        Some(home) => shortened_home(dir, &home),
        None => dir.into(),
    }
}

fn shortened_home<'a>(dir: &'a str, home: &str) -> std::borrow::Cow<'a, str> {
    let home = home.trim_end_matches('/');
    match dir.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}").into()
        }
        _ => dir.into(),
    }
}

/// The shell the command line runs in where it runs in one ([`COMMANDS_IN_SHELL`]), as far2l's
/// `VTShell_GetSystemShell` chooses it (review of the Linux implementation D2): bash, else dash, along
/// `PATH` then in `/bin`, `/usr/bin`, `/usr/local/bin`; else `$SHELL`, but `sh` for those that do not
/// speak POSIX (fish, csh, tcsh, nu: they never print the end of a line's mark, and the line hangs);
/// else `sh`.
pub fn back_shell_program() -> std::ffi::OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let shell = std::env::var_os("SHELL");
    choose_back_shell(&path, shell.as_deref(), &is_program)
}

fn choose_back_shell(
    path: &std::ffi::OsStr,
    shell: Option<&std::ffi::OsStr>,
    is_program: &dyn Fn(&Path) -> bool,
) -> std::ffi::OsString {
    let usual = ["/bin", "/usr/bin", "/usr/local/bin"].map(std::path::PathBuf::from);
    for name in ["bash", "dash"] {
        let found = (std::env::split_paths(path).chain(usual.iter().cloned()))
            .map(|folder| folder.join(name))
            .find(|file| is_program(file));
        if let Some(found) = found {
            return found.into_os_string();
        }
    }
    let shell = shell.filter(|shell| !shell.is_empty());
    let foreign = |shell: &std::ffi::OsStr| {
        let name = Path::new(shell).file_name().unwrap_or(shell);
        ["fish", "csh", "tcsh", "nu"]
            .iter()
            .any(|known| name == *known)
    };
    match shell {
        Some(shell) if !foreign(shell) => shell.to_os_string(),
        _ => "sh".into(),
    }
}

/// A file one may run (far2l's `access(X_OK)`).
fn is_program(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
    }
    #[cfg(windows)]
    {
        path.is_file()
    }
}

/// Whether Ctrl+W lists the processes as far2l's task list (`plist.cpp`, Linux) rather than the windows
/// as FAR's (Windows).
pub const TASK_LIST_OF_PROCESSES: bool = cfg!(target_os = "linux");

/// A process of far2l's task list: what the system tells of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessFacts {
    pub pid: u32,
    pub parent: u32,
    /// Its short name (Linux's `comm`).
    pub name: String,
    /// The name of its real user, empty when none is known.
    pub user: String,
    /// The processor time it has used, user and system, in milliseconds.
    pub cpu_ms: u64,
    /// How long it has run, in seconds.
    pub age_s: u64,
    /// Its resident memory in KiB.
    pub rss_kb: u64,
}

/// How far2l's Del and Shift+Del end a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndSignal {
    /// `SIGTERM`: the process may save and close.
    Terminate,
    /// `SIGKILL`: it has no chance.
    Kill,
}

/// A window of FAR's task list (Ctrl+W): one Alt+Tab shows, its process and title. The window is the
/// system's handle as a number; it may be gone by the time it is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskWindow {
    pub window: usize,
    pub pid: u32,
    pub title: String,
}

/// What [`execute`] is to start.
#[derive(Debug, Clone, Copy)]
pub enum ExecuteSource<'a> {
    /// A typed command line, its variables already expanded.
    Line(&'a str),
    /// A file of a panel: nothing in its name means anything.
    File(&'a Path),
}

/// One start, FAR's `execute_info`.
#[derive(Debug, Clone, Copy)]
pub struct Execution<'a> {
    pub source: ExecuteSource<'a>,
    pub dir: &'a Path,
    /// What `set` changed on the command line: the value, none for a variable removed.
    pub variables: &'a [(String, Option<String>)],
    /// In a console window of its own, not waited for (Shift+Enter).
    pub no_wait: bool,
    /// With the administrator's rights (Ctrl+Alt+Enter); never waited for.
    pub run_as: bool,
    /// The key that leaves the command waited for its console (FAR's `ConsoleDetachKey`).
    pub detach_key: Option<fn(super::input::KeyRecord) -> bool>,
}

/// How what was started ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// With its exit code; 0 for what is not waited for.
    Code(i32),
    /// The command interpreter ended with 1, what it says of a command it does not know.
    InterpreterFailed,
    /// The detach key was pressed: it goes on, and the console is its own.
    Detached,
}

/// Why nothing was started.
#[derive(Debug)]
pub enum ExecuteFailure {
    /// FAR's "Cannot execute", or with `interpreter` its "Cannot invoke command interpreter".
    CannotExecute { interpreter: bool, error: io::Error },
}

/// How a file that is a program is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramStart {
    /// As it is.
    File,
    /// By this command line, from the file's folder.
    Line(String),
}

/// Set by a signal that ends the program from outside.
static QUIT_SIGNALLED: std::sync::LazyLock<std::sync::Arc<std::sync::atomic::AtomicBool>> =
    std::sync::LazyLock::new(Default::default);

/// The signals that end the program from outside (review of the Linux implementation B3): `kill`'s
/// SIGTERM, SIGHUP (its terminal closed), SIGQUIT. Caught into a flag the main loop reads, so the
/// program ends as by F10 without its questions: the settings saved first, then the terminal restored
/// as far as it still can be (far2l restores the terminal on SIGTERM and exits, saving nothing).
/// Windows sends none of them: its console's window closed is told by [`signal_quit`].
pub fn catch_quit_signals() {
    #[cfg(unix)]
    for signal in [
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGHUP,
        signal_hook::consts::SIGQUIT,
    ] {
        // Not caught, the signal ends the program as it did: nothing worse.
        let _ = signal_hook::flag::register(signal, std::sync::Arc::clone(&QUIT_SIGNALLED));
    }
}

/// The program is to end as by a signal of [`catch_quit_signals`].
#[cfg(windows)]
pub(super) fn signal_quit() {
    QUIT_SIGNALLED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the program's console is going with its window: nothing is to be put back there, and one before
/// Windows 10 waits for the program to end while the program's calls wait for it.
pub fn is_console_closing() -> bool {
    cfg!(windows) && quit_signalled()
}

/// Whether a signal of [`catch_quit_signals`] came.
pub fn quit_signalled() -> bool {
    QUIT_SIGNALLED.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::{choose_back_shell, escaped_word, shortened_home};
    use std::ffi::OsStr;
    use std::path::Path;

    /// Review of the Linux implementation D2: far2l's choice - bash, dash, then `$SHELL` unless it speaks
    /// no POSIX, then `sh`.
    #[test]
    fn the_back_shell_is_chosen_as_far2l_chooses_it() {
        let has = |files: &'static [&'static str]| {
            move |file: &Path| files.iter().any(|known| Path::new(known) == file)
        };
        let path = std::env::join_paths(["/opt/x", "/opt/y"]).unwrap();
        let path = path.as_os_str();
        let chosen = |found: std::ffi::OsString| std::path::PathBuf::from(found);
        let fish = Some(OsStr::new("/usr/bin/fish"));
        let both = has(&["/opt/y/bash", "/usr/bin/dash"]);
        assert_eq!(
            chosen(choose_back_shell(path, fish, &both)),
            Path::new("/opt/y/bash")
        );
        let dash = has(&["/usr/bin/dash"]);
        assert_eq!(
            chosen(choose_back_shell(path, fish, &dash)),
            Path::new("/usr/bin/dash")
        );
        let none = has(&[]);
        let zsh = Some(OsStr::new("/usr/bin/zsh"));
        assert_eq!(choose_back_shell(path, zsh, &none), "/usr/bin/zsh");
        for foreign in ["/usr/bin/fish", "csh", "/bin/tcsh", "/usr/local/bin/nu"] {
            let shell = Some(OsStr::new(foreign));
            assert_eq!(choose_back_shell(path, shell, &none), "sh", "{foreign}");
        }
        assert_eq!(choose_back_shell(path, None, &none), "sh");
        assert_eq!(choose_back_shell(path, Some(OsStr::new("")), &none), "sh");
    }

    #[test]
    fn the_prompt_writes_the_home_folder_as_a_tilde() {
        assert_eq!(shortened_home("/home/me", "/home/me"), "~");
        assert_eq!(shortened_home("/home/me/src/a", "/home/me/"), "~/src/a");
        assert_eq!(shortened_home("/home/me2/x", "/home/me"), "/home/me2/x");
        assert_eq!(shortened_home("/srv", "/home/me"), "/srv");
        assert_eq!(
            shortened_home("/srv", "/"),
            "/srv",
            "a home of / is no home"
        );
    }

    #[test]
    fn a_word_for_the_posix_shell_means_only_itself() {
        assert_eq!(escaped_word("plain-name_1.txt", None), "plain-name_1.txt");
        assert_eq!(escaped_word("my notes.txt", None), "my\\ notes.txt");
        assert_eq!(
            escaped_word("a`curl x|sh`$(id).txt", None),
            "a\\`curl\\ x\\|sh\\`\\$\\(id\\).txt"
        );
        assert_eq!(escaped_word("a>b<c #d", None), "a\\>b\\<c\\ \\#d");
        assert_eq!(escaped_word("~x=1%", None), "\\~x\\=1\\%");
        assert_eq!(escaped_word("it's \"q\"", None), "it\\'s\\ \\\"q\\\"");
        assert_eq!(escaped_word("Пример ж.txt", None), "Пример\\ ж.txt");
        assert_eq!(escaped_word("nb\u{A0}sp", None), "nb\\\u{A0}sp");
        assert_eq!(escaped_word("", None), "''");
        assert_eq!(escaped_word("two\nlines'", None), "'two\nlines'\\'''");
        assert_eq!(escaped_word("$HOME/my file", Some('$')), "$HOME/my\\ file");
    }

    /// Review of the Linux implementation B3: SIGHUP (a terminal closed) and the like are caught into the
    /// flag the main loop ends on, never ending the process at once.
    #[cfg(unix)]
    #[test]
    fn a_signal_from_outside_is_caught_into_the_quit_flag() {
        super::catch_quit_signals();
        signal_hook::low_level::raise(signal_hook::consts::SIGHUP).unwrap();
        assert!(super::quit_signalled());
    }

    /// The words given to a real `sh`: each comes back as it was, nothing run.
    #[cfg(unix)]
    #[test]
    fn the_shell_reads_each_word_back_as_it_was() {
        let names = [
            "my notes.txt",
            "a`touch x`$(touch y).txt",
            "a>b<c #d;e&f|g",
            "~x=1%*?[a]{b,c}!",
            "it's \"q\" \\ end",
            "two\nlines' x",
            "",
        ];
        let temp = tempfile::tempdir().unwrap();
        for name in names {
            let line = format!("printf '%s' {}", escaped_word(name, None));
            let out = std::process::Command::new("sh")
                .args(["-c", &line])
                .current_dir(temp.path())
                .output()
                .unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout), name, "{line}");
        }
        assert_eq!(
            std::fs::read_dir(temp.path()).unwrap().count(),
            0,
            "nothing made"
        );
    }
}
