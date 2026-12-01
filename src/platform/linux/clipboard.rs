//! The clipboard on Linux (S7.5b), found as far2l finds its own (`WinPortMain.cpp`, `TTYBackend.cpp`):
//! under WSL Windows' clipboard (far2l's `wslgclip.sh`: `clip.exe` puts, PowerShell reads where it runs
//! a VBScript), then a desktop's (Wayland's `wl-copy` / `wl-paste`; X11's through `xclip` or `xsel`,
//! where far2l links X11 itself) and, with none of them, far2l's clipboard in a file of the user's
//! cache, which the program's instances share. A program is waited for 2 s at most (review R30), as on
//! Windows, counted once it has the text; one that fails (a `DISPLAY` that is gone, a selection's owner
//! that does not answer) gives way to the file for the rest of the session, so the keys wait for it
//! once (review of the Linux implementation B11). A vertical block is marked in the program only (far2l's external clipboards keep no marks
//! either); files go to a desktop's file managers as a URI list, cut ones in GNOME's form.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// How long a clipboard program is waited for, the text it is given included (another program may hold
/// the selection and not answer; review R1v F6: 10 s for the text came before these 2 s).
const CALL_WAIT: Duration = Duration::from_secs(2);
/// How long the output of a program that ended is waited for (a child of its may hold the pipe).
const OUTPUT_WAIT: Duration = Duration::from_millis(200);
const POLL: Duration = Duration::from_millis(10);

/// Where the clipboard is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    /// WSL: Windows' clipboard.
    Windows,
    Wayland,
    Xclip,
    Xsel,
    /// far2l's own clipboard: a file in the user's cache.
    File(PathBuf),
}

/// The session's clipboard program failed: the file is the clipboard from now on.
static PROGRAM_FAILED: AtomicBool = AtomicBool::new(false);

/// The session's clipboard once chosen.
static PLACE: OnceLock<Place> = OnceLock::new();
/// Whether it is being chosen ahead, off the screen's thread.
static CHOOSING: AtomicBool = AtomicBool::new(false);

/// The clipboard chosen at the start on a thread of its own (review R1v F6: its programs were looked
/// for in every folder of the PATH at the first Ctrl+Ins, on the screen's thread - one on a dead
/// automount held the program).
pub fn choose_clipboard_ahead() {
    CHOOSING.store(true, Ordering::Relaxed);
    let _ = std::thread::Builder::new()
        .name("clipboard choice".to_string())
        .spawn(|| {
            PLACE.get_or_init(chosen);
        });
}

fn chosen() -> Place {
    choose(&|name| std::env::var_os(name), &on_path)
}

/// Where the clipboard is: the file until the choice made ahead is there.
fn place() -> Place {
    if PROGRAM_FAILED.load(Ordering::Relaxed) {
        return file_place();
    }
    if let Some(place) = PLACE.get() {
        return place.clone();
    }
    if CHOOSING.load(Ordering::Relaxed) {
        return file_place();
    }
    PLACE.get_or_init(chosen).clone()
}

fn file_place() -> Place {
    Place::File(cache_file(&|name| std::env::var_os(name)))
}

/// `call` at the session's clipboard; when its program fails, at the file from now on (review B11).
/// What the place cannot do at all (files on the file's clipboard) is no failure of its program.
fn with_fallback<T>(call: impl Fn(&Place) -> io::Result<T>) -> io::Result<T> {
    let place = place();
    match call(&place) {
        Err(error)
            if !matches!(place, Place::File(_)) && error.kind() != io::ErrorKind::Unsupported =>
        {
            PROGRAM_FAILED.store(true, Ordering::Relaxed);
            call(&file_place())
        }
        done => done,
    }
}

/// The clipboard of the session `var` describes, `found` telling the programs on the path.
fn choose(var: &dyn Fn(&str) -> Option<OsString>, found: &dyn Fn(&str) -> bool) -> Place {
    let set = |name: &str| var(name).is_some_and(|value| !value.is_empty());
    if set("WSL_DISTRO_NAME") && found("clip.exe") && found("powershell.exe") {
        Place::Windows
    } else if set("WAYLAND_DISPLAY") && found("wl-copy") && found("wl-paste") {
        Place::Wayland
    } else if set("DISPLAY") && found("xclip") {
        Place::Xclip
    } else if set("DISPLAY") && found("xsel") {
        Place::Xsel
    } else {
        Place::File(cache_file(var))
    }
}

/// `nova-commander/clipboard` in `$XDG_CACHE_HOME`, else in `~/.cache` (far2l's `InMyCache`); with no
/// home `nova-commander-<uid>/clipboard` in the temporary folder.
fn cache_file(var: &dyn Fn(&str) -> Option<OsString>) -> PathBuf {
    let cache = (var("XDG_CACHE_HOME").map(PathBuf::from))
        .filter(|folder| folder.is_absolute())
        .or_else(|| {
            (var("HOME").filter(|home| !home.is_empty()))
                .map(|home| Path::new(&home).join(".cache"))
        });
    match cache {
        Some(cache) => cache.join("nova-commander").join("clipboard"),
        None => {
            let uid = rustix::process::geteuid().as_raw();
            (std::env::temp_dir().join(format!("nova-commander-{uid}"))).join("clipboard")
        }
    }
}

/// `file`'s folder when it is the user's own, that no one else may write (review of the Linux
/// implementation A6: one another user made first in `/tmp` would get the text, or swap it).
fn own_folder(file: &Path) -> io::Result<&Path> {
    let folder = file.parent().unwrap_or(Path::new("/"));
    if crate::platform::files::is_own(folder, 0o022) {
        return Ok(folder);
    }
    let error = format!(
        "The clipboard's folder {} is not the user's own",
        folder.display()
    );
    Err(io::Error::new(io::ErrorKind::PermissionDenied, error))
}

fn on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|folder| super::process::is_runnable(&folder.join(name)))
    })
}

/// The clipboard's text, `None` when it holds none.
pub fn clipboard_text() -> io::Result<Option<String>> {
    with_fallback(read)
}

fn read(place: &Place) -> io::Result<Option<String>> {
    let text = match place {
        // Windows' line breaks become the system's.
        Place::Windows => read_program(powershell_read())?.map(|text| text.replace("\r\n", "\n")),
        Place::Wayland => read_program(command("wl-paste", &["--no-newline"]))?,
        Place::Xclip => read_program(command("xclip", &["-selection", "clipboard", "-out"]))?,
        Place::Xsel => read_program(command("xsel", &["--clipboard", "--output"]))?,
        Place::File(file) => match own_folder(file).and_then(|_| std::fs::read(file)) {
            Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(_) if !file.exists() => None,
            Err(error) => return Err(error),
        },
    };
    Ok(text.filter(|text| !text.is_empty()))
}

/// PowerShell writing the clipboard's text as UTF-8, nothing added.
fn powershell_read() -> Command {
    command(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8;[Console]::Out.Write((Get-Clipboard -Raw))",
        ],
    )
}

/// Puts `text` on the clipboard.
pub fn set_clipboard_text(text: &str) -> io::Result<()> {
    with_fallback(|place| put(place, text, None))?;
    *marked() = None;
    Ok(())
}

/// Puts `text` on the clipboard as a vertical block (FAR's `set_vtext`).
pub fn set_clipboard_column_text(text: &str) -> io::Result<()> {
    with_fallback(|place| put(place, text, None))?;
    *marked() = Some(text.to_string());
    Ok(())
}

/// Whether the clipboard's text is the vertical block the program put last.
pub fn clipboard_is_column() -> io::Result<bool> {
    let Some(column) = marked().clone() else {
        return Ok(false);
    };
    Ok(clipboard_text()?.is_some_and(|text| same_text(&text, &column)))
}

/// The same text but for its line breaks (Windows' clipboard turns them into its own).
fn same_text(one: &str, other: &str) -> bool {
    one.replace("\r\n", "\n") == other.replace("\r\n", "\n")
}

/// The vertical block the program put last.
fn marked() -> MutexGuard<'static, Option<String>> {
    static MARKED: Mutex<Option<String>> = Mutex::new(None);
    MARKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Puts files on the clipboard for a desktop's file manager: copied (a URI list), or moved when `cut`
/// (GNOME's list, which GTK's file managers read).
pub fn set_clipboard_files(paths: &[PathBuf], cut: bool) -> io::Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let (kind, list) = file_list(paths, cut);
    with_fallback(|place| put(place, &list, Some(kind)))?;
    *marked() = None;
    Ok(())
}

/// The MIME type and the text of `paths` for a file manager.
fn file_list(paths: &[PathBuf], cut: bool) -> (&'static str, String) {
    let uris = paths.iter().map(|path| file_uri(path));
    if cut {
        let lines: Vec<String> = std::iter::once("cut".to_string()).chain(uris).collect();
        ("x-special/gnome-copied-files", lines.join("\n"))
    } else {
        ("text/uri-list", uris.map(|uri| uri + "\r\n").collect())
    }
}

/// `file://` and the path's bytes, percent-encoded but for the unreserved ones and `/` (RFC 3986).
fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

/// `text` on the clipboard at `place`, as `kind` when it is no plain text.
fn put(place: &Place, text: &str, kind: Option<&str>) -> io::Result<()> {
    let typed = |mut command: Command, option: &str| {
        if let Some(kind) = kind {
            command.args([option, kind]);
        }
        command
    };
    match (place, kind) {
        (Place::Windows, None) => {
            let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            write_program(command("clip.exe", &[]), units)
        }
        (Place::Wayland, _) => write_program(typed(command("wl-copy", &[]), "--type"), text.into()),
        (Place::Xclip, _) => {
            let xclip = command("xclip", &["-selection", "clipboard", "-in"]);
            write_program(typed(xclip, "-target"), text.into())
        }
        (Place::Xsel, None) => {
            write_program(command("xsel", &["--clipboard", "--input"]), text.into())
        }
        (Place::File(file), None) => write_file(file, text.as_bytes()),
        _ => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "files go on the clipboard of a desktop only (wl-copy or xclip)",
        )),
    }
}

/// `bytes` in `file`, only the user reading it, in a folder of the user's own; the old text stays until
/// the new one is whole.
fn write_file(file: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if let Some(folder) = file.parent() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true).mode(0o700).create(folder)?;
    }
    let folder = own_folder(file)?;
    let temporary = folder.join(format!(".clipboard-{}", std::process::id()));
    // One a run with this process number left behind; the folder is the user's alone.
    let _ = std::fs::remove_file(&temporary);
    let mut out = crate::platform::files::create_new_private(&temporary)?;
    let written = out.write_all(bytes).and_then(|()| out.sync_all());
    drop(out);
    let moved = written.and_then(|()| std::fs::rename(&temporary, file));
    if moved.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    moved
}

fn command(program: &str, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.args(args);
    command
}

/// What `command` writes, `None` when it fails (an empty clipboard, for the desktop's programs).
fn read_program(mut command: Command) -> io::Result<Option<String>> {
    use std::os::unix::process::CommandExt;
    // A process group of its own: a child it leaves holding the pipe ends with it (review R1v F8).
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = command.spawn()?;
    let mut out = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no output"))?;
    let reader = std::thread::Builder::new()
        .name("clipboard".to_string())
        .spawn(move || {
            let mut bytes = Vec::new();
            out.read_to_end(&mut bytes).map(|_| bytes)
        })?;
    let status = wait_for(&mut child, CALL_WAIT)?;
    // Joined only once it ended: a pipe still held by what the program left is not waited for.
    let ended = Instant::now();
    while !reader.is_finished() && ended.elapsed() < OUTPUT_WAIT {
        std::thread::sleep(POLL);
    }
    if !reader.is_finished() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "The program holding the clipboard left its output open",
        ));
    }
    let bytes = reader
        .join()
        .map_err(|_| io::Error::other("the clipboard's reader stopped"))??;
    Ok(status
        .success()
        .then(|| String::from_utf8_lossy(&bytes).into_owned()))
}

/// Runs `command` with `input`. Its process group is its own: X11's and Wayland's programs stay to hand
/// the text out, and Ctrl+C or the terminal closing does not take it away.
fn write_program(mut command: Command, input: Vec<u8>) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = command.spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("no input"))?;
    let writer = std::thread::Builder::new()
        .name("clipboard".to_string())
        .spawn(move || stdin.write_all(&input))?;
    // One wait for taking the text and answering.
    let started = Instant::now();
    while !writer.is_finished() && started.elapsed() < CALL_WAIT {
        std::thread::sleep(POLL);
    }
    let status = wait_for(&mut child, CALL_WAIT.saturating_sub(started.elapsed()))?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "the clipboard's program failed ({status})"
        )))
    }
}

/// `child`'s end, waited for up to `limit`; past it the child is killed.
fn wait_for(child: &mut Child, limit: Duration) -> io::Result<ExitStatus> {
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if started.elapsed() >= limit {
            // Its group too (what it started), while it is not waited for yet.
            if let Some(group) = i32::try_from(child.id())
                .ok()
                .and_then(rustix::process::Pid::from_raw)
            {
                let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "The program holding the clipboard does not answer",
            ));
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review of the Linux implementation B11: a clipboard program that fails gives way to the file for
    /// the rest of the session; what a place cannot do at all is no failure of its program.
    #[test]
    fn a_failing_program_gives_way_to_the_file() {
        let asked = std::cell::RefCell::new(Vec::new());
        let unsupported = with_fallback(|place| {
            asked.borrow_mut().push(place.clone());
            if matches!(place, Place::File(_)) {
                Ok(())
            } else {
                Err(io::Error::from(io::ErrorKind::Unsupported))
            }
        });
        let first = asked.borrow().first().cloned();
        if !matches!(first, Some(Place::File(_))) {
            assert!(unsupported.is_err() && asked.borrow().len() == 1);
            asked.borrow_mut().clear();
            let gone = with_fallback(|place| {
                asked.borrow_mut().push(place.clone());
                match place {
                    Place::File(_) => Ok(()),
                    _ => Err(io::Error::from(io::ErrorKind::TimedOut)),
                }
            });
            assert!(gone.is_ok());
            assert!(matches!(asked.borrow().last(), Some(Place::File(_))));
            assert!(matches!(place(), Place::File(_)), "the file from now on");
            PROGRAM_FAILED.store(false, Ordering::Relaxed);
        }
    }

    fn session(vars: &[(&str, &str)], programs: &[&str]) -> Place {
        let var = |name: &str| {
            (vars.iter().find(|(known, _)| *known == name)).map(|(_, value)| OsString::from(value))
        };
        choose(&var, &|name| programs.contains(&name))
    }

    #[test]
    fn the_clipboard_is_found_as_far2l_finds_it() {
        let all = [
            "clip.exe",
            "powershell.exe",
            "wl-copy",
            "wl-paste",
            "xclip",
            "xsel",
        ];
        let desktop = [("WAYLAND_DISPLAY", "wayland-0"), ("DISPLAY", ":0")];
        let wsl = [desktop.as_slice(), &[("WSL_DISTRO_NAME", "Ubuntu")]].concat();
        assert_eq!(session(&wsl, &all), Place::Windows, "WSL first");
        assert_eq!(session(&desktop, &all), Place::Wayland);
        assert_eq!(
            session(&desktop, &["wl-copy", "xsel"]),
            Place::Xsel,
            "Wayland needs both"
        );
        assert_eq!(
            session(&[("DISPLAY", ":0")], &all),
            Place::Xclip,
            "xclip before xsel"
        );
        let home = [
            ("HOME", "/home/me"),
            ("XDG_CACHE_HOME", "cache"),
            ("DISPLAY", ""),
        ];
        assert_eq!(
            session(&home, &all),
            Place::File(PathBuf::from("/home/me/.cache/nova-commander/clipboard")),
            "no desktop; a relative cache folder is not taken"
        );
        let cache = [("HOME", "/home/me"), ("XDG_CACHE_HOME", "/var/c")];
        assert_eq!(
            session(&cache, &[]),
            Place::File(PathBuf::from("/var/c/nova-commander/clipboard"))
        );
    }

    #[test]
    fn files_go_as_a_uri_list_and_cut_ones_in_gnomes_form() {
        let paths = [PathBuf::from("/home/me/a b"), PathBuf::from("/tmp/ж~1.txt")];
        assert_eq!(
            file_list(&paths, false),
            (
                "text/uri-list",
                "file:///home/me/a%20b\r\nfile:///tmp/%D0%B6~1.txt\r\n".to_string()
            )
        );
        assert_eq!(
            file_list(&paths, true),
            (
                "x-special/gnome-copied-files",
                "cut\nfile:///home/me/a%20b\nfile:///tmp/%D0%B6~1.txt".to_string()
            )
        );
    }

    #[test]
    fn the_file_clipboard_keeps_the_text_for_its_user_only() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let place = Place::File(temp.path().join("cache").join("clipboard"));
        assert_eq!(read(&place).unwrap(), None, "nothing put yet");
        put(&place, "one\ntwo", None).unwrap();
        put(&place, "три\n", None).unwrap();
        assert_eq!(read(&place).unwrap().as_deref(), Some("три\n"));
        let Place::File(file) = &place else {
            unreachable!()
        };
        let mode = std::fs::metadata(file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(
            std::fs::read_dir(temp.path().join("cache"))
                .unwrap()
                .count(),
            1,
            "no leftovers"
        );
        let files = put(&place, "file:///a\r\n", Some("text/uri-list"));
        assert_eq!(files.unwrap_err().kind(), io::ErrorKind::Unsupported);
        let folder = std::fs::metadata(temp.path().join("cache")).unwrap();
        assert_eq!(
            folder.permissions().mode() & 0o777,
            0o700,
            "made the user's only"
        );
    }

    /// Review of the Linux implementation A6: a clipboard folder others may write (one another user made
    /// first in `/tmp`) is neither written nor read.
    #[test]
    fn a_clipboard_folder_others_may_write_is_not_used() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("shared");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("clipboard"), "theirs").unwrap();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o777)).unwrap();
        let place = Place::File(folder.join("clipboard"));
        let error = put(&place, "mine", None).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(
            read(&place).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            std::fs::read_to_string(folder.join("clipboard")).unwrap(),
            "theirs"
        );
        let none = session(&[], &[]);
        let uid = rustix::process::geteuid().as_raw();
        let expected = std::env::temp_dir().join(format!("nova-commander-{uid}/clipboard"));
        assert_eq!(
            none,
            Place::File(expected),
            "no home: a folder of the user's number"
        );
    }

    #[test]
    fn a_program_is_read_and_one_that_fails_holds_nothing() {
        let read = read_program(command("printf", &["a\\nb"])).unwrap();
        assert_eq!(read.as_deref(), Some("a\nb"));
        assert_eq!(read_program(command("false", &[])).unwrap(), None);
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("put");
        let script = format!("cat > '{}'", file.display());
        write_program(command("sh", &["-c", &script]), b"text".to_vec()).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "text");
        assert!(write_program(command("false", &[]), Vec::new()).is_err());
    }

    #[test]
    fn a_program_that_does_not_answer_is_killed() {
        let mut child = command("sleep", &["5"]).spawn().unwrap();
        let started = Instant::now();
        let error = wait_for(&mut child, Duration::from_millis(50)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(2), "not waited for");
        assert!(child.try_wait().unwrap().is_some(), "killed and reaped");
    }

    #[test]
    fn a_vertical_block_is_the_same_text_whatever_its_line_breaks() {
        assert!(same_text("a\r\nb\r\n", "a\nb\n"));
        assert!(!same_text("a\nb", "a\nc"));
    }
}
