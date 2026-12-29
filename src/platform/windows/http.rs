//! A GET by WinHTTP (ADR-0036): the system's proxy settings (`WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY`) and
//! certificates, redirects followed as WinHTTP's default does (never from `https` to `http`). Windows 7
//! and 8 do not know that proxy setting: the machine's WinHTTP proxy there, and TLS 1.2 asked for, which
//! they have but do not offer by themselves.

use std::ffi::c_void;
use std::io::{self, Write};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
    WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_FLAG_SECURE, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2,
    WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts,
};
use windows_sys::core::BOOL;

use super::wide;
use crate::lang::msg;
use crate::platform::net::{Request, parse_url, status_error, stopped};

/// How long a connection, a send and each block's wait may take.
const TIMEOUT_MS: i32 = 30_000;
/// One read's most.
const BLOCK: usize = 64 * 1024;

/// A WinHTTP handle, closed when dropped.
struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle WinHttpOpen / Connect / OpenRequest returned, closed once, here.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn handle(raw: *mut c_void) -> io::Result<Handle> {
    match raw.is_null() {
        true => Err(last_error()),
        false => Ok(Handle(raw)),
    }
}

fn check(done: BOOL) -> io::Result<()> {
    match done {
        0 => Err(last_error()),
        _ => Ok(()),
    }
}

/// WinHTTP's error, its common ones told in words (the system's messages do not have WinHTTP's).
fn last_error() -> io::Error {
    let error = io::Error::last_os_error();
    let text = match error.raw_os_error() {
        Some(12002) => msg!(NetTimedOut, "The server did not answer in time."),
        Some(12007) => msg!(NetNoName, "The server's name could not be resolved."),
        Some(12029 | 12030) => msg!(NetNoConnection, "No connection with the server."),
        Some(12175 | 12037 | 12038 | 12044 | 12045) => msg!(
            NetSecurity,
            "The server's certificate could not be trusted."
        ),
        _ => return error,
    };
    io::Error::other(format!("{} ({error})", text.text()))
}

/// The status of the request's answer.
fn status(request: &Handle) -> io::Result<u32> {
    let mut status = 0u32;
    let mut size = u32::try_from(size_of::<u32>()).unwrap_or(4);
    // SAFETY: the number is written into `status`, `size` its bytes; no name, no index.
    let done = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &raw mut size,
            null_mut(),
        )
    };
    check(done).map(|()| status)
}

/// A session with the system's proxy settings; before Windows 8.1 an old one.
fn session(agent: &str) -> io::Result<Handle> {
    match open_session(agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY) {
        Err(error) if error.raw_os_error() == Some(INVALID_PARAMETER) => old_session(agent),
        opened => opened,
    }
}

/// `ERROR_INVALID_PARAMETER`: an access type the system does not know.
const INVALID_PARAMETER: i32 = 87;

/// Windows 7's and 8's: the proxy WinHTTP itself is set to, TLS 1.2 only (what the servers take).
fn old_session(agent: &str) -> io::Result<Handle> {
    let session = open_session(agent, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY)?;
    let protocols = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2;
    let size = u32::try_from(size_of::<u32>()).unwrap_or(4);
    // SAFETY: the session's handle; the option is a DWORD, read during the call.
    check(unsafe {
        WinHttpSetOption(
            session.0,
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            (&raw const protocols).cast(),
            size,
        )
    })?;
    Ok(session)
}

fn open_session(agent: &str, access: u32) -> io::Result<Handle> {
    let agent = wide(agent);
    // SAFETY: a NUL-terminated string that outlives the call; no proxy named (the system's).
    handle(unsafe { WinHttpOpen(agent.as_ptr(), access, null(), null(), 0) })
}

/// The request sent and its answer's head read: its handle (the session's and the connection's kept
/// alive beside it).
fn send(request: &Request) -> io::Result<[Handle; 3]> {
    let url = parse_url(request.url)?;
    let session = session(request.agent)?;
    // SAFETY: the session's handle; the times in milliseconds (the name's too: WinHTTP's 0 is none).
    check(unsafe {
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)
    })?;
    let host = wide(url.host);
    // SAFETY: the session's handle, a NUL-terminated name.
    let connection = handle(unsafe { WinHttpConnect(session.0, host.as_ptr(), url.port, 0) })?;
    let (verb, path) = (wide("GET"), wide(url.path));
    let flags = if url.secure { WINHTTP_FLAG_SECURE } else { 0 };
    // SAFETY: the connection's handle, NUL-terminated strings; no version, referrer or types (the
    // defaults).
    let opened = unsafe {
        WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            flags,
        )
    };
    let opened = handle(opened)?;
    let headers: String = (request.headers.iter())
        .map(|(name, value)| format!("{name}: {value}\r\n"))
        .collect();
    if !headers.is_empty() {
        let headers = wide(&headers);
        // SAFETY: the request's handle; the headers NUL-terminated (the length -1 says so).
        let added = unsafe {
            WinHttpAddRequestHeaders(
                opened.0,
                headers.as_ptr(),
                u32::MAX,
                WINHTTP_ADDREQ_FLAG_ADD,
            )
        };
        check(added)?;
    }
    // SAFETY: the request's handle; no more headers and no body.
    check(unsafe { WinHttpSendRequest(opened.0, null(), 0, null(), 0, 0, 0) })?;
    // SAFETY: the request's handle, the reserved pointer null.
    check(unsafe { WinHttpReceiveResponse(opened.0, null_mut()) })?;
    Ok([opened, connection, session])
}

pub fn http_get(
    request: &Request,
    sink: &mut dyn Write,
    done: &AtomicU64,
    stop: &dyn Fn() -> bool,
) -> io::Result<()> {
    let handles = send(request)?;
    let opened = &handles[0];
    let status = status(opened)?;
    if !(200..300).contains(&status) {
        return Err(status_error(status));
    }
    let mut block = vec![0u8; BLOCK];
    let most = u32::try_from(BLOCK).unwrap_or(u32::MAX);
    loop {
        if stop() {
            return Err(stopped());
        }
        let mut read = 0u32;
        // SAFETY: `block` holds `most` bytes; the count written into `read`.
        check(unsafe {
            WinHttpReadData(opened.0, block.as_mut_ptr().cast(), most, &raw mut read)
        })?;
        let read_now = usize::try_from(read).unwrap_or(0).min(BLOCK);
        if read_now == 0 {
            return Ok(());
        }
        sink.write_all(&block[..read_now])?;
        done.fetch_add(u64::from(read), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_access_type_the_system_does_not_know_is_told_by_its_error() {
        let error = open_session("test", 0xFFFF).err().unwrap();
        assert_eq!(error.raw_os_error(), Some(INVALID_PARAMETER));
    }

    #[test]
    fn the_session_of_the_old_systems_opens_too() {
        assert!(old_session("test").is_ok());
    }
}
