//! The `adb` server of the user's (ADR-0043 §8): a program on this computer that has the phones with USB
//! debugging on and passes requests to them. Asked at its port as `adb` itself does; started by the user's
//! own `adb` when it does not run.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::phone::Fault;

/// The server's port unless `ANDROID_ADB_SERVER_PORT` names another.
const PORT: u16 = 5037;
/// A server on this computer answers at once, or there is none.
const ANSWER: Duration = Duration::from_millis(300);
/// A phone that says nothing for so long is not there any more.
const SILENCE: Duration = Duration::from_secs(60);
/// The server answers of itself at once: one that does not has hung, and the plugin goes on without it
/// (its other phones, by MTP, with it).
const HOST: Duration = Duration::from_secs(2);
/// How long the server may take to start: it looks for the phones first.
const START: Duration = Duration::from_secs(15);

/// A phone the server knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub serial: String,
    /// `device`, `unauthorized`, `offline`...
    pub state: String,
    pub model: String,
}

#[derive(Debug, Clone, Copy)]
pub struct Server {
    address: SocketAddr,
}

/// A connection to the server, then through it to a service of a phone's.
pub struct Link {
    stream: TcpStream,
}

/// Whatever breaks the way to the server: the phone is asked over a new one.
fn lost(_: std::io::Error) -> Fault {
    Fault::Gone
}

impl Link {
    /// Exactly the bytes asked for.
    pub fn fill(&mut self, buffer: &mut [u8]) -> Result<(), Fault> {
        self.stream.read_exact(buffer).map_err(lost)
    }

    /// What has come, none at the end.
    pub fn some(&mut self, buffer: &mut [u8]) -> Result<usize, Fault> {
        self.stream.read(buffer).map_err(lost)
    }

    pub fn send(&mut self, data: &[u8]) -> Result<(), Fault> {
        self.stream.write_all(data).map_err(lost)
    }

    /// The whole of what comes up to the end, as text.
    pub fn rest(&mut self) -> Result<String, Fault> {
        let mut data = Vec::new();
        self.stream.read_to_end(&mut data).map_err(lost)?;
        Ok(String::from_utf8_lossy(&data).into_owned())
    }

    /// The server's text: its length in four hexadecimal digits before it.
    fn text(&mut self) -> Result<String, Fault> {
        let mut length = [0; 4];
        self.fill(&mut length)?;
        let length = std::str::from_utf8(&length).ok();
        let length = length.and_then(|text| usize::from_str_radix(text, 16).ok());
        let mut data = vec![0; length.ok_or(Fault::Gone)?];
        self.fill(&mut data)?;
        Ok(String::from_utf8_lossy(&data).into_owned())
    }

    /// A request, agreed to by the server or by the phone.
    pub fn request(&mut self, text: &str) -> Result<(), Fault> {
        self.send(format!("{:04x}{text}", text.len()).as_bytes())?;
        let mut answer = [0; 4];
        self.fill(&mut answer)?;
        match &answer {
            b"OKAY" => Ok(()),
            b"FAIL" => Err(refused(&self.text()?)),
            _ => Err(Fault::Gone),
        }
    }
}

/// Why the server does not pass a request on.
fn refused(text: &str) -> Fault {
    let gone = ["not found", "offline", "closed", "no devices"];
    match text {
        text if text.contains("unauthorized") => Fault::Untrusted,
        text if text.contains("insufficient permissions") => Fault::NoRights,
        text if gone.iter().any(|word| text.contains(word)) => Fault::Gone,
        text => Fault::Other(text.to_string()),
    }
}

/// A phone in a line of the server's list: the serial number, the state, then `model:Pixel_6` and others.
fn known(line: &str) -> Option<Known> {
    let (serial, rest) = line.trim().split_once(char::is_whitespace)?;
    let rest = rest.trim();
    let state = match rest.starts_with("no permissions") {
        true => "no permissions",
        false => rest.split_whitespace().next()?,
    };
    let model = (rest.split_whitespace()).find_map(|word| word.strip_prefix("model:"));
    Some(Known {
        serial: serial.to_string(),
        state: state.to_string(),
        model: model.unwrap_or_default().replace('_', " "),
    })
}

impl Server {
    /// The server of this computer.
    pub fn here() -> Self {
        let port = std::env::var("ANDROID_ADB_SERVER_PORT");
        let port = port.ok().and_then(|port| port.parse().ok());
        Self::at(port.unwrap_or(PORT))
    }

    pub fn at(port: u16) -> Self {
        Self {
            address: SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        }
    }

    fn link(self) -> Result<Link, Fault> {
        let open = || {
            let stream = TcpStream::connect_timeout(&self.address, ANSWER)?;
            // A read that took so long is the connection's end: nothing is read over it after that.
            stream.set_read_timeout(Some(SILENCE))?;
            stream.set_write_timeout(Some(SILENCE))?;
            stream.set_nodelay(true)?;
            Ok(Link { stream })
        };
        open().map_err(lost)
    }

    /// The server's answer to a question to itself.
    fn ask(self, question: &str) -> Result<String, Fault> {
        let mut link = self.link()?;
        link.stream.set_read_timeout(Some(HOST)).map_err(lost)?;
        link.request(question)?;
        link.text()
    }

    pub fn phones(self) -> Result<Vec<Known>, Fault> {
        let listed = self.ask("host:devices-l")?;
        Ok(listed.lines().filter_map(known).collect())
    }

    /// What the phone can do beyond the oldest one's ways.
    pub fn features(self, serial: &str) -> Result<Vec<String>, Fault> {
        let listed = self.ask(&format!("host-serial:{serial}:features"))?;
        Ok(listed.trim().split(',').map(str::to_string).collect())
    }

    /// A service of the phone `serial`: `sync:`, `exec:<command>`.
    pub fn service(self, serial: &str, service: &str) -> Result<Link, Fault> {
        let mut link = self.link()?;
        link.request(&format!("host:transport:{serial}"))?;
        link.request(service)?;
        Ok(link)
    }

    /// Whether the server runs; started by the user's own `adb` else, tried once, as it takes its time.
    pub fn wake(self) -> bool {
        static TRIED: AtomicBool = AtomicBool::new(false);
        if self.link().is_ok() {
            return true;
        }
        if TRIED.swap(true, Ordering::Relaxed) {
            return false;
        }
        program().is_some_and(|program| start(&program)) && self.link().is_ok()
    }
}

/// The `adb` the user has: on the `PATH`, then where Android's tools are put.
fn program() -> Option<PathBuf> {
    let name = format!("adb{}", std::env::consts::EXE_SUFFIX);
    let folder = |variable: &str, inside: &str| {
        let folder = std::env::var_os(variable).map(PathBuf::from)?;
        Some(folder.join(inside))
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
    folders.extend(
        [
            folder("ANDROID_HOME", "platform-tools"),
            folder("ANDROID_SDK_ROOT", "platform-tools"),
            folder("LOCALAPPDATA", "Android/Sdk/platform-tools"),
            folder("HOME", "Android/Sdk/platform-tools"),
        ]
        .into_iter()
        .flatten(),
    );
    // Never one of the folder the program happens to be in.
    let whole = folders.into_iter().filter(|folder| folder.is_absolute());
    whole
        .map(|folder| folder.join(&name))
        .find(|file| file.is_file())
}

/// `adb start-server`, waited for; the server stays, as after any use of `adb`.
fn start(program: &Path) -> bool {
    let mut command = Command::new(program);
    command.arg("start-server");
    // The server would keep these open as long as it runs.
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let since = Instant::now();
    while since.elapsed() < START {
        match child.try_wait() {
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            ended => {
                return ended.is_ok_and(|status| status.is_some_and(|status| status.success()));
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
