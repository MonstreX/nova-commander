//! A GET by the system's `curl`, else `wget` (ADR-0036): the program links no TLS library, and every
//! desktop Linux has one of the two. Its output read in blocks; a stop kills it.

use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::lang::msg;
use crate::platform::net::{Request, parse_url, status_error, stopped};

/// How long a connection, or a pause in the answer, may take, in seconds.
const TIMEOUT: &str = "30";
/// One read's most.
const BLOCK: usize = 64 * 1024;

/// `curl` failing on an answer other than 2xx, following redirects (from https to https only, as
/// WinHTTP), quiet but for its error; the user's `.curlrc` not read (`-q`, first).
fn curl(request: &Request) -> Command {
    let secure = parse_url(request.url).is_ok_and(|url| url.secure);
    let mut command = Command::new("curl");
    command.args([
        "-q",
        "-fsSL",
        "--proto",
        "=http,https",
        "--proto-redir",
        if secure { "=https" } else { "=http,https" },
        "--connect-timeout",
        TIMEOUT,
    ]);
    command.args([
        "--speed-limit",
        "1",
        "--speed-time",
        TIMEOUT,
        "-A",
        request.agent,
    ]);
    for (name, value) in request.headers {
        command.arg("-H").arg(format!("{name}: {value}"));
    }
    command.arg("--").arg(request.url);
    command
}

/// `wget` writing the body to its output, the user's `.wgetrc` not read.
fn wget(request: &Request) -> Command {
    let mut command = Command::new("wget");
    command.args(["--no-config", "-q", "-O", "-", "--timeout", TIMEOUT]);
    command.args(["-U", request.agent]);
    for (name, value) in request.headers {
        command.arg(format!("--header={name}: {value}"));
    }
    command.arg("--").arg(request.url);
    command
}

/// The first of `curl` and `wget` the system has, started.
fn started(request: &Request) -> io::Result<(Child, &'static str)> {
    for (made, name) in [(curl(request), "curl"), (wget(request), "wget")] {
        let mut command = made;
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        match command.spawn() {
            Ok(child) => return Ok((child, name)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    let text = msg!(
        NetNoDownloader,
        "Neither curl nor wget was found: one of them downloads."
    );
    Err(io::Error::new(io::ErrorKind::NotFound, text.text()))
}

pub fn http_get(
    request: &Request,
    sink: &mut dyn Write,
    done: &AtomicU64,
    stop: &dyn Fn() -> bool,
) -> io::Result<()> {
    // A web address only, never an option or a file for the tool.
    parse_url(request.url)?;
    let (mut child, name) = started(request)?;
    let read = copy(&mut child, sink, done, stop);
    if read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    read?;
    if status.success() {
        return Ok(());
    }
    let mut said = String::new();
    if let Some(mut errors) = child.stderr.take() {
        let _ = errors.read_to_string(&mut said);
    }
    let said = said.trim();
    if let Some(answered) = answered_status(said) {
        return Err(status_error(answered));
    }
    if let Some(error) = (name == "wget")
        .then(|| wget_error(status.code()))
        .flatten()
    {
        return Err(error);
    }
    Err(io::Error::other(match said.is_empty() {
        true => format!("{name}: {status}"),
        false => said.to_string(),
    }))
}

/// What `wget -q`'s exit code means (it says nothing else): its manual's codes, as WinHTTP's errors
/// are told.
fn wget_error(code: Option<i32>) -> Option<io::Error> {
    let text = match code? {
        4 => msg!(NetNoConnection, "No connection with the server."),
        5 => msg!(
            NetSecurity,
            "The server's certificate could not be trusted."
        ),
        8 => msg!(NetServerRefused, "The server refused the request."),
        _ => return None,
    };
    Some(io::Error::other(text.text()))
}

/// The server's status in curl's `-f` failure ("The requested URL returned error: 404").
fn answered_status(said: &str) -> Option<u32> {
    let (_, after) = said.rsplit_once("returned error: ")?;
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The child's output into `sink` until it ends or `stop` says so.
fn copy(
    child: &mut Child,
    sink: &mut dyn Write,
    done: &AtomicU64,
    stop: &dyn Fn() -> bool,
) -> io::Result<()> {
    let Some(mut output) = child.stdout.take() else {
        return Ok(());
    };
    let mut block = vec![0u8; BLOCK];
    loop {
        if stop() {
            return Err(stopped());
        }
        let read = output.read(&mut block)?;
        if read == 0 {
            return Ok(());
        }
        sink.write_all(&block[..read])?;
        done.fetch_add(u64::try_from(read).unwrap_or(0), Ordering::Relaxed);
    }
}
