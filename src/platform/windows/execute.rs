//! Starting a command line or a file as FAR's `Execute` (`execute.cpp`): a program found is started
//! directly, without the command interpreter; what cannot be started that way goes to the shell's
//! association; what the shell does not find, and every complex line, to the interpreter.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, MAX_PATH, WAIT_TIMEOUT};
use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
use windows_sys::Win32::System::Console::GetConsoleWindow;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, PROCESS_INFORMATION, PROCESS_NAME_WIN32,
    QueryFullProcessImageNameW, STARTUPINFOW, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_CLASSNAME, SEE_MASK_FLAG_NO_UI, SEE_MASK_NO_CONSOLE, SEE_MASK_NOASYNC,
    SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::console_keys::is_key_waiting;
use super::exact::exact_path;
use super::interpreter::{find_program, part_line};
use super::program::{is_gui_program, is_program};
use super::wide;
use crate::platform::files::Attributes;
use crate::platform::input::KeyRecord;
use crate::platform::process::{Ended, ExecuteFailure, ExecuteSource, Execution};

const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_FILENAME_EXCED_RANGE: i32 = 206;
const ERROR_EXE_MACHINE_TYPE_MISMATCH: i32 = 216;
const ERROR_DIRECTORY: i32 = 267;
/// The user said no to the administrator's prompt: nothing to report (FAR).
const ERROR_CANCELLED: i32 = 1223;

/// How often the keys waiting for the command are looked at for the detach key (FAR's 100 ms).
const DETACH_CHECK_MS: u32 = 100;

const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
const CREATE_DEFAULT_ERROR_MODE: u32 = 0x0400_0000;

/// FAR's `source_mode`: what is known of the thing to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Known {
    /// A typed line: whatever it names.
    Nothing,
    /// A typed name no file was found for. Only the shell may know it (`App Paths`, an address):
    /// `CreateProcessW` would look in this process's own current folder, not the panel's.
    NotFound,
    /// A file of the panel that is a program.
    Program,
    /// Another file of the panel: only the shell can open it.
    Document,
}

/// What is started and how.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    command: String,
    parameters: String,
    interpreter: bool,
    known: Known,
}

/// Starts what `request` asks for; the exit code of what was waited for, 0 for the rest.
pub fn execute(request: &Execution) -> Result<Ended, ExecuteFailure> {
    set_variables(request.variables);
    let Some(target) = target(request) else {
        return Ok(Ended::Code(0));
    };
    let target = administrator_target(target, request);
    let error = match attempt(&target, request) {
        Ok(code) => return Ok(code),
        Err(error) => error,
    };
    // FAR: what neither the system nor the shell found may be one of the interpreter's own.
    if let ExecuteSource::Line(line) = request.source
        && !target.interpreter
        && error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND)
    {
        let target = interpreter_target(line, request);
        return attempt(&target, request).or_else(|error| failed(error, true));
    }
    failed(error, target.interpreter)
}

/// `set`'s variables, as FAR sets its own: what is started inherits them, however it is started, and the
/// search along `PATH` sees them.
fn set_variables(variables: &[(String, Option<String>)]) {
    for (name, value) in variables {
        // The system takes no such names, and the call would end the program.
        if name.is_empty() || name.contains(['=', '\0']) {
            continue;
        }
        // SAFETY: the environment of a Windows process is guarded by the system's own lock.
        unsafe {
            match value.as_ref().filter(|value| !value.contains('\0')) {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
    }
}

fn failed(error: io::Error, interpreter: bool) -> Result<Ended, ExecuteFailure> {
    if error.raw_os_error() == Some(ERROR_CANCELLED) {
        Ok(Ended::Code(0))
    } else {
        Err(ExecuteFailure::CannotExecute { interpreter, error })
    }
}

/// `None`: the line has only spaces in it.
fn target(request: &Execution) -> Option<Target> {
    match request.source {
        ExecuteSource::File(path) => {
            let name = path.file_name()?.to_string_lossy();
            Some(Target {
                command: path.to_string_lossy().into_owned(),
                parameters: String::new(),
                interpreter: false,
                known: if is_program(&name, Attributes::default()) {
                    Known::Program
                } else {
                    Known::Document
                },
            })
        }
        ExecuteSource::Line(line) => {
            let Some((command, parameters)) = part_line(line) else {
                return Some(interpreter_target(line, request));
            };
            if command.is_empty() {
                return None;
            }
            let found = find_program(&command, request.dir);
            Some(Target {
                known: found.as_ref().map_or(Known::NotFound, |_| Known::Nothing),
                command: found.map_or(command, |found| found.to_string_lossy().into_owned()),
                parameters,
                interpreter: false,
            })
        }
    }
}

/// FAR's `UseComspec` with its default `ComspecArguments`: `/S` makes cmd strip exactly the outer quotes.
/// An elevated cmd starts in the system folder whatever it is told, so with the administrator's rights
/// it goes to the panel's folder first, and runs nothing if it cannot (a mapped drive it does not see).
/// Not FAR: `del *` would delete in the system folder.
fn interpreter_target(line: &str, request: &Execution) -> Target {
    let parameters = if request.run_as {
        format!("/S /C \"cd /d \"{}\" && {line}\"", request.dir.display())
    } else {
        format!("/S /C \"{line}\"")
    };
    Target {
        command: std::env::var("COMSPEC").unwrap_or_else(|_| {
            let cmd = super::system_folder().join(r"System32\cmd.exe");
            cmd.to_string_lossy().into_owned()
        }),
        parameters,
        interpreter: true,
        known: Known::Nothing,
    }
}

/// With the administrator's rights, what the interpreter runs goes through [`interpreter_target`].
fn administrator_target(target: Target, request: &Execution) -> Target {
    if !request.run_as || target.interpreter || !runs_in_interpreter(&target) {
        return target;
    }
    let line = full_line(&target);
    interpreter_target(&line, request)
}

/// The quoted program and its parameters (FAR's `full_command`).
fn full_line(target: &Target) -> String {
    if target.parameters.is_empty() {
        format!("\"{}\"", target.command)
    } else {
        format!("\"{}\" {}", target.command, target.parameters)
    }
}

/// The interpreter itself, however it is named, or a batch file, which only it can run. The system drops
/// spaces and dots at a name's end, so they do not hide what the file is.
fn runs_in_interpreter(target: &Target) -> bool {
    if target.interpreter {
        return true;
    }
    let name = file_name(&target.command);
    let interpreter = std::env::var("COMSPEC").unwrap_or_default();
    name.ends_with(".bat")
        || name.ends_with(".cmd")
        || name == "cmd"
        || name == "cmd.exe"
        || name == file_name(&interpreter)
}

/// The last part of a path in lower case, without spaces and dots at its end.
fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .trim_end_matches([' ', '.'])
        .to_lowercase()
}

/// FAR's `execute_impl`: the system first, unless only the shell can do it, then the shell.
fn attempt(target: &Target, request: &Execution) -> io::Result<Ended> {
    if !matches!(target.known, Known::Document | Known::NotFound) && !request.run_as {
        let started = with_short_names(target, request.dir, |target, dir| {
            start_process(target, dir, request)
        });
        match started {
            Ok(code) => return Ok(code),
            Err(error) if error.raw_os_error() == Some(ERROR_EXE_MACHINE_TYPE_MISMATCH) => {
                return Err(error);
            }
            Err(_) => {}
        }
    }
    with_short_names(target, request.dir, |target, dir| {
        shell_execute(target, dir, request)
    })
}

/// FAR's `exec_with_short_names_fallback`: a program's or a folder's name too long for the system is tried
/// again by its short name, when it has one.
fn with_short_names(
    target: &Target,
    dir: &Path,
    start: impl Fn(&Target, &Path) -> io::Result<Ended>,
) -> io::Result<Ended> {
    let (mut short, mut short_dir) = (None, None);
    loop {
        let result = start(
            short.as_ref().unwrap_or(target),
            short_dir.as_deref().unwrap_or(dir),
        );
        let code = result.as_ref().err().and_then(io::Error::raw_os_error);
        let shortened = match code {
            Some(ERROR_FILENAME_EXCED_RANGE) if short.is_none() => {
                short = short_name(Path::new(&target.command), LONGEST_FILE).map(|name| Target {
                    command: name.to_string_lossy().into_owned(),
                    ..target.clone()
                });
                short.is_some()
            }
            Some(ERROR_DIRECTORY) if short_dir.is_none() => {
                short_dir = short_name(dir, LONGEST_FOLDER);
                short_dir.is_some()
            }
            _ => false,
        };
        if !shortened {
            return result;
        }
    }
}

/// The longest names the system starts by, a folder's without the separator after it.
const LONGEST_FILE: usize = MAX_PATH as usize - 2;
const LONGEST_FOLDER: usize = MAX_PATH as usize - 3;

/// The short name (8.3) of a path longer than `longest`; none for one that is not, or whose short name is
/// too long as well (a disk may keep none).
fn short_name(path: &Path, longest: usize) -> Option<PathBuf> {
    let length = |path: &OsStr| path.encode_wide().count();
    if length(path.as_os_str()) <= longest {
        return None;
    }
    let long: Vec<u16> = (exact_path(path).as_os_str().encode_wide())
        .chain([0])
        .collect();
    let mut buffer = vec![0u16; 32768];
    // SAFETY: `long` is NUL-terminated and `buffer` as long as told.
    let taken = unsafe {
        GetShortPathNameW(
            long.as_ptr(),
            buffer.as_mut_ptr(),
            u32::try_from(buffer.len()).unwrap_or(0),
        )
    };
    let taken = usize::try_from(taken).unwrap_or(0);
    let short = OsString::from_wide(buffer.get(..taken)?);
    let short = without_exact_prefix(&short.to_string_lossy());
    (taken > 0 && length(short.as_ref()) <= longest).then(|| PathBuf::from(short))
}

/// A path as programs know it, from the form without limits.
fn without_exact_prefix(path: &str) -> String {
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).to_string(),
    }
}

/// The folder for the system's calls, a separator after it: a name may end with a space (FAR's
/// `AddEndSlash`).
fn folder_for_call(dir: &Path) -> Vec<u16> {
    let separator = u16::from(b'\\');
    let mut units: Vec<u16> = dir.as_os_str().encode_wide().collect();
    if !matches!(units.last(), Some(&last) if last == separator || last == u16::from(b'/')) {
        units.push(separator);
    }
    units.push(0);
    units
}

/// FAR's `execute_createprocess`. No application name: with one, a batch file with a funny name fails
/// (FAR's comment), and the name given is the file started.
fn start_process(target: &Target, dir: &Path, request: &Execution) -> io::Result<Ended> {
    let mut line = wide(&full_line(target));
    let directory = folder_for_call(dir);
    let flags = if request.no_wait {
        CREATE_NEW_CONSOLE
    } else {
        0
    };
    let process = create_process(&mut line, &directory, flags)?;
    Ok(finish(process, target, request))
}

/// `CreateProcessW` of `line` in `directory`; the process's handle (its thread's is closed).
fn create_process(line: &mut [u16], directory: &[u16], flags: u32) -> io::Result<HANDLE> {
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: `line` is a writable NUL-terminated buffer, as the call requires; `directory` is
    // NUL-terminated; `startup` and `process` are live and of the right size for the call.
    let started = unsafe {
        CreateProcessW(
            null(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_DEFAULT_ERROR_MODE | flags,
            null_mut(),
            directory.as_ptr(),
            &raw const startup,
            &raw mut process,
        )
    } != 0;
    if !started {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the thread's handle is owned here and closed once.
    unsafe { CloseHandle(process.hThread) };
    Ok(process.hProcess)
}

/// The class given to the shell for a file known to be there, so that it does not turn
/// `path\name` into `path\name.exe`; a link needs none (FAR).
fn known_class(target: &Target) -> Option<String> {
    if matches!(target.known, Known::Nothing | Known::NotFound) {
        return None;
    }
    let extension = Path::new(&target.command)
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned());
    match extension {
        Some(extension) if extension.eq_ignore_ascii_case("lnk") => None,
        Some(extension) => Some(format!(".{extension}")),
        None => Some(".".to_string()),
    }
}

/// FAR's `execute_shell`: the association, or the administrator's rights with the `runas` verb.
fn shell_execute(target: &Target, dir: &Path, request: &Execution) -> io::Result<Ended> {
    let wait = !request.no_wait;
    let file = wide(&target.command);
    let parameters = wide(&target.parameters);
    let directory = folder_for_call(dir);
    let verb = wide("runas");
    let class = known_class(target).map(|class| wide(&class));
    let mut mask = SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS;
    if wait {
        mask |= SEE_MASK_NO_CONSOLE;
    }
    if class.is_some() {
        mask |= SEE_MASK_CLASSNAME;
    }
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: mask,
        // SAFETY: no arguments; a process without a console gets a null window.
        hwnd: unsafe { GetConsoleWindow() },
        lpVerb: if request.run_as {
            verb.as_ptr()
        } else {
            null()
        },
        lpFile: file.as_ptr(),
        lpParameters: if target.parameters.is_empty() {
            null()
        } else {
            parameters.as_ptr()
        },
        lpDirectory: directory.as_ptr(),
        lpClass: class.as_ref().map_or(null(), |class| class.as_ptr()),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    let done = {
        // The shell's extensions are COM objects; not for the wait after, which takes no messages.
        let _com = super::com::Apartment::enter();
        // SAFETY: `info` is a fully initialised SHELLEXECUTEINFOW of the right size; its strings are
        // NUL-terminated and live until the call returns.
        match unsafe { ShellExecuteExW(&mut info) } {
            0 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    };
    done?;
    Ok(finish(info.hProcess, target, request))
}

/// Waits for a process, unless it has a window of its own (FAR's `after_process_creation`) or nothing
/// is to be waited for; its handle is closed. The command is not tied to the program, as FAR's is not:
/// it goes on in the console it has when the program is gone.
fn finish(process: HANDLE, target: &Target, request: &Execution) -> Ended {
    if process.is_null() {
        return Ended::Code(0);
    }
    let ended = if request.no_wait || image_is_gui(process) {
        Ended::Code(0)
    } else {
        match wait_for(process, request.detach_key) {
            Ended::Code(1) if target.interpreter => Ended::InterpreterFailed,
            ended => ended,
        }
    };
    // SAFETY: `process` is owned here and closed once.
    unsafe { CloseHandle(process) };
    ended
}

/// FAR's `wait_for_process`: until the process ends or its user presses the detach key, which is only
/// looked at: the command reads it too.
fn wait_for(process: HANDLE, detach_key: Option<fn(KeyRecord) -> bool>) -> Ended {
    // SAFETY: `process` is a live handle the system gave.
    while unsafe { WaitForSingleObject(process, DETACH_CHECK_MS) } == WAIT_TIMEOUT {
        if detach_key.is_some_and(is_key_waiting) {
            return Ended::Detached;
        }
    }
    let mut code = 0u32;
    // SAFETY: `process` is live; `code` is a live local.
    unsafe { GetExitCodeProcess(process, &raw mut code) };
    Ended::Code(code.cast_signed())
}

fn image_is_gui(process: HANDLE) -> bool {
    let mut name = [0u16; 32768];
    let mut length = name.len() as u32;
    // SAFETY: `process` is a live handle; `name` holds `length` characters.
    let read = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            name.as_mut_ptr(),
            &raw mut length,
        )
    } != 0;
    read && is_gui_program(Path::new(&String::from_utf16_lossy(
        &name[..length as usize],
    )))
}

#[cfg(test)]
#[path = "execute_tests.rs"]
mod tests;
