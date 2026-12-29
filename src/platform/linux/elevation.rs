//! The elevated helper on Linux (ADR-0007, S7.5-elevation; far2l's `sudo_client`: the behaviour, not the
//! code): the program's own file started through `sudo -A -k` in a session of its own with no terminal,
//! the password asked by the program itself (far2l's askpass: `sudo` runs this program again as
//! `SUDO_ASKPASS`, which hands the prompt to the program over a socket and prints the answer); the
//! helper reaches the program over a Unix socket in a folder only the user may enter. Each end makes
//! sure of the process at the other: the program takes only a root process under the `sudo` it started,
//! the helper only the program that runs its own file.

use std::collections::hash_map::RandomState;
use std::ffi::OsString;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::platform::elevation::{PasswordAsker, PipeAccess};

/// The variable that makes the program `sudo`'s askpass: the socket to ask the program over.
const ASKPASS_VARIABLE: &str = "NOVA_COMMANDER_ASKPASS";
/// How often a wait for a connection looks whether to go on.
const ACCEPT_SLICE: Duration = Duration::from_millis(50);
/// How long the askpass waits for the user's answer (sudo's own default `passwd_timeout` is 5 min).
const ANSWER_WAIT: Duration = Duration::from_secs(300);
/// How many levels under the `sudo` started the helper may be (`sudo`, its monitor, the command).
const SUDO_DEPTH: usize = 3;
const SOCKET: &str = "socket";

static ASKER: Mutex<Option<Arc<PasswordAsker>>> = Mutex::new(None);

/// The askpass's questions open now: the wait for the helper does not count while the user types
/// (review of S7.6k: 15 s took the typing too).
static ASKING: AtomicUsize = AtomicUsize::new(0);

/// The program's dialog for `sudo`'s password (far2l's `SudoAskpassImpl`); none: no password asked.
pub fn set_password_asker(asker: Arc<PasswordAsker>) {
    *ASKER.lock().unwrap_or_else(PoisonError::into_inner) = Some(asker);
}

fn password_asker() -> Option<Arc<PasswordAsker>> {
    ASKER.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Whether this process has the administrator's rights.
pub fn is_administrator() -> bool {
    rustix::process::geteuid().is_root()
}

/// Whether a helper could do more than this process: not root already, `sudo` there. Never in a test.
pub fn can_elevate() -> bool {
    !cfg!(test) && !is_administrator() && sudo_program().is_some()
}

/// `sudo` from `PATH`, only a root-owned setuid one: a program of the user's first on `PATH` would
/// otherwise get the password typed in the program's dialog. A debug build takes any (the stand's
/// stand-in, `tmp/e2e/linux_sudo.sh`).
fn sudo_program() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    (std::env::split_paths(&path))
        .map(|folder| folder.join("sudo"))
        .find(|candidate| {
            candidate.is_file() && (cfg!(debug_assertions) || is_setuid_root(candidate))
        })
}

/// Owned by root with the setuid bit, as the system's `sudo` is.
fn is_setuid_root(file: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(file).is_ok_and(|meta| meta.uid() == 0 && meta.mode() & 0o4000 != 0)
}

/// Permission denied (`EACCES`) or not permitted (`EPERM`: another's owner, an immutable file): what root
/// cures.
pub fn needs_rights(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(libc::EACCES | libc::EPERM))
}

/// A folder of its own for the socket: `$XDG_RUNTIME_DIR` (the user's, in memory) or the temporary
/// folder, with a name hard to guess; no spaces, as the helper's arguments are split at them.
pub fn new_pipe_name() -> String {
    let random = || RandomState::new().build_hasher().finish();
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute() && folder.is_dir())
        .filter(|folder| !folder.as_os_str().as_bytes().contains(&b' '))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let name = format!(
        "nova-commander-elevation-{}-{:016x}{:016x}",
        std::process::id(),
        random(),
        random()
    );
    base.join(name).to_string_lossy().into_owned()
}

/// The socket's folder: a name of [`new_pipe_name`] is one already; a bare one (the tests') is in the
/// temporary folder.
fn folder_of(name: &str) -> PathBuf {
    let name = Path::new(name);
    match name.is_absolute() {
        true => name.to_path_buf(),
        false => std::env::temp_dir().join(name),
    }
}

/// A path's bytes, nothing lost.
pub fn encode_path(path: &Path) -> Vec<u8> {
    path.as_os_str().as_bytes().to_vec()
}

/// `None` for a NUL inside: a call would stop at it, at a shorter name.
pub fn decode_path(bytes: &[u8]) -> Option<PathBuf> {
    (!bytes.contains(&0)).then(|| OsString::from_vec(bytes.to_vec()).into())
}

/// A socket in a folder made for it, the user's only (0700); the folder goes with it.
#[derive(Debug)]
struct Place {
    folder: PathBuf,
}

impl Place {
    fn make(folder: &Path) -> io::Result<Self> {
        std::fs::DirBuilder::new().mode(0o700).create(folder)?;
        Ok(Self {
            folder: folder.to_path_buf(),
        })
    }

    fn socket(&self) -> PathBuf {
        self.folder.join(SOCKET)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.socket());
        let _ = std::fs::remove_dir(&self.folder);
    }
}

/// The program's end of the socket, before the helper connected.
#[derive(Debug)]
pub struct PipeListener {
    listener: UnixListener,
    access: PipeAccess,
    _place: Place,
}

impl PipeListener {
    /// The socket `name/socket`; fails if the folder is there already.
    pub fn create(name: &str, access: PipeAccess) -> io::Result<Self> {
        let place = Place::make(&folder_of(name))?;
        let listener = UnixListener::bind(place.socket())?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            access,
            _place: place,
        })
    }

    /// Waits for the helper up to `timeout`, giving up when `alive` says its process is gone. Taken
    /// only from `expected_client` or a process under it (`sudo` starts the helper as its child), and,
    /// for the real helper, a root one.
    pub fn accept_while(
        self,
        expected_client: u32,
        timeout: Duration,
        alive: &dyn Fn() -> bool,
    ) -> io::Result<PipeStream> {
        let deadline = std::cell::Cell::new(Instant::now().checked_add(timeout));
        let mut refusals = 0;
        loop {
            let waiting = || {
                if ASKING.load(Ordering::Relaxed) > 0 {
                    deadline.set(Instant::now().checked_add(timeout));
                }
                deadline.get()
            };
            let stream = match accept_until(&self.listener, &waiting, alive) {
                Ok(stream) => stream,
                Err(error) if refusals > 0 && error.kind() == io::ErrorKind::TimedOut => {
                    return Err(refused("the socket's client is not the helper"));
                }
                Err(error) => return Err(error),
            };
            let (pid, uid) = peer(&stream)?;
            let root = match self.access {
                PipeAccess::Administrators => uid == 0,
                #[cfg(test)]
                PipeAccess::CurrentUser => true,
            };
            // Another process first is let go, not taken for the helper's failure (review of S7.6k).
            if root && descends_from(pid, expected_client) {
                stream.set_nonblocking(false)?;
                return Ok(PipeStream { stream });
            }
            refusals += 1;
        }
    }
}

/// The first connection before the deadline `waiting` gives each time (none: no end), while `alive`.
fn accept_until(
    listener: &UnixListener,
    waiting: &dyn Fn() -> Option<Instant>,
    alive: &dyn Fn() -> bool,
) -> io::Result<UnixStream> {
    loop {
        match listener.accept() {
            Ok((stream, _)) => return Ok(stream),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if waiting().is_some_and(|deadline| Instant::now() >= deadline) {
                    return Err(io::Error::from(io::ErrorKind::TimedOut));
                }
                if !alive() {
                    return Err(io::Error::from(io::ErrorKind::BrokenPipe));
                }
                std::thread::sleep(ACCEPT_SLICE);
            }
            Err(error) => return Err(error),
        }
    }
}

fn refused(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, what)
}

/// The process and user at the socket's other end (`SO_PEERCRED`: as they were when it connected;
/// rustix's, no `unsafe`: ADR-0029, review of the Linux implementation E12).
fn peer(stream: &UnixStream) -> io::Result<(u32, u32)> {
    let credentials = rustix::net::sockopt::socket_peercred(stream)?;
    let pid = u32::try_from(credentials.pid.as_raw_nonzero().get())
        .map_err(|_| refused("no process at the other end"))?;
    Ok((pid, credentials.uid.as_raw()))
}

/// The parent of a process (`/proc/PID/stat`'s fourth field).
fn parent_of(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, after) = stat.rsplit_once(')')?;
    after.split_whitespace().nth(1)?.parse().ok()
}

/// Whether `pid` is `ancestor` or at most [`SUDO_DEPTH`] levels under it.
fn descends_from(pid: u32, ancestor: u32) -> bool {
    let mut current = pid;
    for _ in 0..=SUDO_DEPTH {
        if current == ancestor {
            return true;
        }
        match parent_of(current) {
            Some(parent) if parent != current && parent != 0 => current = parent,
            _ => return false,
        }
    }
    false
}

/// A connected socket.
#[derive(Debug)]
pub struct PipeStream {
    stream: UnixStream,
}

impl Read for PipeStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.stream.read(buffer)
    }
}

impl Write for PipeStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.stream.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

/// The helper's side: connects and goes on only if the process at the other end is `server_pid` and
/// runs this same program file.
pub fn connect_pipe(name: &str, server_pid: u32) -> io::Result<PipeStream> {
    let stream = UnixStream::connect(folder_of(name).join(SOCKET))?;
    let (pid, uid) = peer(&stream)?;
    // `sudo` names who ran it: the program must be that user's.
    let sudo_user = std::env::var("SUDO_UID")
        .ok()
        .and_then(|uid| uid.parse::<u32>().ok());
    if pid != server_pid
        || !runs_this_program(server_pid)
        || sudo_user.is_some_and(|own| own != uid)
    {
        return Err(refused("the socket's server is not this program"));
    }
    // The user's own links are followed as root's are (review C3); a stranger's are not.
    super::pinned::act_for(uid);
    Ok(PipeStream { stream })
}

/// far2l's and FAR's check of the other end: the same program file as this process.
fn runs_this_program(pid: u32) -> bool {
    let own = std::fs::read_link("/proc/self/exe");
    let other = std::fs::read_link(format!("/proc/{pid}/exe"));
    matches!((own, other), (Ok(own), Ok(other)) if own == other)
}

/// The `sudo` that runs the helper, and its askpass's socket while it may ask.
#[derive(Debug)]
pub struct HelperProcess {
    /// `None` once handed to a reaper.
    child: Mutex<Option<Child>>,
    askpass: Option<Askpass>,
}

/// How long the end of a `sudo` is waited for before a thread of its own waits on (review of the Linux
/// implementation B9).
const SUDO_END_WAIT: Duration = Duration::from_secs(2);

impl HelperProcess {
    pub fn process_id(&self) -> u32 {
        let child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        child.as_ref().map_or(0, Child::id)
    }

    pub fn is_running(&self) -> bool {
        let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }

    /// The helper connected: its askpass asks no more, its socket and thread go.
    pub fn connected(&mut self) {
        self.askpass = None;
    }
}

/// `sudo` ended with what started it (a start that failed, a helper gone, the program's end): given
/// [`SUDO_END_WAIT`] to end (the helper under it ends as its socket closes), then killed where it may
/// be (`sudo` waiting for a password; one running as root refuses), and waited for by a thread of its
/// own, so no zombie stays and the caller never waits on a stuck helper (review B9).
impl Drop for HelperProcess {
    fn drop(&mut self) {
        let taken = self.child.get_mut().unwrap_or_else(PoisonError::into_inner);
        let Some(mut child) = taken.take() else {
            return;
        };
        let deadline = Instant::now() + SUDO_END_WAIT;
        while matches!(child.try_wait(), Ok(None)) {
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = std::thread::Builder::new()
                    .name("sudo reaper".to_string())
                    .spawn(move || {
                        let _ = child.wait();
                    });
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// far2l's launch: `sudo -A -k` (the password always asked, by the askpass), in a session of its own
/// so `sudo` never reads the terminal, its output nowhere, from `/`. `arguments` follow the program.
pub fn start_helper(arguments: &str) -> io::Result<HelperProcess> {
    // No test ever starts anything as root.
    if cfg!(test) {
        return Err(io::Error::from(io::ErrorKind::Unsupported));
    }
    let program = crate::platform::program::own_exe()?;
    let askpass = password_asker().map(Askpass::start).transpose()?;
    let mut command = Command::new(sudo_program().ok_or(io::ErrorKind::NotFound)?);
    command
        .args(["-A", "-k", "--"])
        .arg(&program)
        .args(arguments.split_whitespace())
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(askpass) = &askpass {
        command
            .env("SUDO_ASKPASS", &program)
            .env(ASKPASS_VARIABLE, askpass.place.socket());
    }
    // SAFETY: `setsid` only, between fork and exec: async-signal-safe, no memory touched.
    unsafe {
        command.pre_exec(|| {
            rustix::process::setsid().map_err(io::Error::from)?;
            Ok(())
        });
    }
    let child = command.spawn()?;
    if let Some(askpass) = &askpass {
        askpass.serve_for(child.id());
    }
    Ok(HelperProcess {
        child: Mutex::new(Some(child)),
        askpass,
    })
}

/// The askpass's socket: `sudo`'s askpass (this program again) asks through it; the program's dialog
/// answers.
#[derive(Debug)]
struct Askpass {
    place: Arc<Place>,
    stop: Arc<AtomicBool>,
    listener: Arc<UnixListener>,
    asker: AskerHandle,
}

/// The asker, shown in `Debug` by name only.
#[derive(Clone)]
struct AskerHandle(Arc<PasswordAsker>);

impl std::fmt::Debug for AskerHandle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("PasswordAsker")
    }
}

impl Askpass {
    fn start(asker: Arc<PasswordAsker>) -> io::Result<Self> {
        let place = Place::make(Path::new(&format!("{}-askpass", new_pipe_name())))?;
        let listener = UnixListener::bind(place.socket())?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            place: Arc::new(place),
            stop: Arc::new(AtomicBool::new(false)),
            listener: Arc::new(listener),
            asker: AskerHandle(asker),
        })
    }

    /// Answers the askpass of the `sudo` with process id `sudo` until it ends or this goes.
    fn serve_for(&self, sudo: u32) {
        let (place, stop) = (Arc::clone(&self.place), Arc::clone(&self.stop));
        let (listener, asker) = (Arc::clone(&self.listener), self.asker.clone());
        let _ = std::thread::Builder::new()
            .name("sudo askpass".to_string())
            .spawn(move || {
                let _keep = place;
                let alive = || !stop.load(Ordering::Relaxed) && process_alive(sudo);
                while let Ok(stream) = accept_until(&listener, &|| None, &alive) {
                    let mine = peer(&stream).is_ok_and(|(pid, _)| descends_from(pid, sudo));
                    if mine {
                        let _ = answer(stream, &*asker.0);
                    }
                }
            });
    }
}

impl Drop for Askpass {
    /// The thread stops at its next look; the socket and its folder go at once (the program may be
    /// ending).
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = std::fs::remove_file(self.place.socket());
        let _ = std::fs::remove_dir(&self.place.folder);
    }
}

/// A question of the askpass open while it lives.
struct Asking;

impl Asking {
    fn open() -> Self {
        ASKING.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        ASKING.fetch_sub(1, Ordering::Relaxed);
    }
}

fn process_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// One askpass's question: its prompt as a line, the password as a line back (nothing: cancelled).
fn answer(stream: UnixStream, asker: &PasswordAsker) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(ANSWER_WAIT))?;
    let mut reader = io::BufReader::new(&stream);
    let mut prompt = String::new();
    io::BufRead::read_line(&mut reader, &mut prompt)?;
    let reply = {
        let _open = Asking::open();
        asker(prompt.trim_end_matches('\n'))
    };
    let mut writer = &stream;
    match reply {
        Some(password) if !password.contains('\n') => {
            writer.write_all(format!("+{password}\n").as_bytes())
        }
        _ => writer.write_all(b"-\n"),
    }
}

/// The socket to ask the program over when this process is `sudo`'s askpass.
pub fn askpass_socket() -> Option<OsString> {
    std::env::var_os(ASKPASS_VARIABLE)
}

/// The program as `sudo`'s askpass: the prompt sent to the program at `socket`, the password printed;
/// 1 when cancelled or the program cannot be asked (sudo then fails).
pub fn run_askpass(socket: &std::ffi::OsStr, prompt: &str) -> i32 {
    match ask_program(socket, prompt) {
        Some(password) => {
            let mut out = io::stdout();
            let line = format!("{password}\n");
            match out.write_all(line.as_bytes()).and_then(|()| out.flush()) {
                Ok(()) => 0,
                Err(_) => 1,
            }
        }
        None => 1,
    }
}

/// The program's answer to `prompt` over `socket`; none when cancelled or not asked.
fn ask_program(socket: &std::ffi::OsStr, prompt: &str) -> Option<String> {
    let stream = UnixStream::connect(socket).ok()?;
    let mut writer = &stream;
    let line = format!("{}\n", prompt.replace('\n', " "));
    writer.write_all(line.as_bytes()).ok()?;
    let mut reply = String::new();
    io::BufRead::read_line(&mut io::BufReader::new(&stream), &mut reply).ok()?;
    let password = reply.strip_prefix('+')?;
    Some(password.strip_suffix('\n').unwrap_or(password).to_string())
}

#[cfg(test)]
#[path = "elevation_tests.rs"]
mod tests;
