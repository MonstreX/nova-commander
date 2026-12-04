//! Downloads through the system (ADR-0036): a URL's body read by Windows' WinHTTP (the system's
//! certificates and proxy), on Linux by the system's `curl` or else `wget`; no TLS library is linked into
//! the program. Redirects are followed; an answer other than 2xx is an error.

use std::io::{self, Write};
use std::sync::atomic::AtomicU64;

use crate::lang::msg;

/// The end of the name of this system's file among a release's (ADR-0036); none where no release has
/// one.
pub const RELEASE_PACKAGE: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("-windows-x64.zip")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("-linux-x86_64.tar.gz")
} else {
    None
};

/// A GET request: its address (`https://`, or `http://` for the tests' local server), the program's
/// name for the server (`User-Agent`) and more headers.
pub struct Request<'a> {
    pub url: &'a str,
    pub agent: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
}

/// `request`'s body written into `sink`; `done` counts its bytes as they come (another thread may show
/// it), `stop` is asked between blocks and ends it with [`stopped`].
pub fn get(
    request: &Request,
    sink: &mut dyn Write,
    done: &AtomicU64,
    stop: &dyn Fn() -> bool,
) -> io::Result<()> {
    super::os::http_get(request, sink, done, stop)
}

/// The error of a download `stop` ended.
pub fn stopped() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "stopped")
}

/// Whether `error` is [`stopped`]'s.
pub fn is_stopped(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::Interrupted
}

/// The error of a server's answer other than 2xx.
pub fn status_error(status: u32) -> io::Error {
    let text = msg!(
        NetServerAnswered,
        "The server answered with the status {0}."
    )
    .fill(&[&status]);
    io::Error::other(StatusError { status, text })
}

/// The status of [`status_error`]'s error; none for any other error.
pub fn status_of(error: &io::Error) -> Option<u32> {
    let status = error.get_ref()?.downcast_ref::<StatusError>()?;
    Some(status.status)
}

/// A server's answer other than 2xx: its status, and the text told.
#[derive(Debug)]
struct StatusError {
    status: u32,
    text: String,
}

impl std::fmt::Display for StatusError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.text)
    }
}

impl std::error::Error for StatusError {}

/// A URL's parts as a connection takes them.
#[derive(Debug, PartialEq, Eq)]
pub struct Url<'a> {
    pub secure: bool,
    pub host: &'a str,
    pub port: u16,
    /// The path with its query, `/` at least.
    pub path: &'a str,
}

/// `url`'s parts: `http` or `https`, a host, a port when not the scheme's own; none for anything else.
pub fn parse_url(url: &str) -> io::Result<Url<'_>> {
    let wrong = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("not a web address: {url}"),
        )
    };
    let (secure, rest) = match url.split_once("://") {
        Some(("https", rest)) => (true, rest),
        Some(("http", rest)) => (false, rest),
        _ => return Err(wrong()),
    };
    let (authority, path) = match rest.find('/') {
        Some(at) => rest.split_at(at),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().map_err(|_| wrong())?),
        None => (authority, if secure { 443 } else { 80 }),
    };
    if host.is_empty() || host.contains(['@', '[', ']', ' ']) {
        return Err(wrong());
    }
    Ok(Url {
        secure,
        host,
        port,
        path,
    })
}

#[cfg(test)]
#[path = "net_tests.rs"]
mod tests;
