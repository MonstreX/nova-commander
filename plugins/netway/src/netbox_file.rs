//! NetBox's session files (`*.netbox`, its F5 "Export" of the stored sessions, `TXmlStorage`): XML,
//! `<NetBox version="2.1"><Sessions><Session name="Work/db">`, each setting an element named as WinSCP's
//! key (`HostName`, `PortNumber`, `FSProtocol`...), a flag `true` / `false`. Read here so FAR's sessions
//! come over by copying (a tester's request, 2026-12-02): F5 of the files onto the sessions panel imports
//! them, Enter on one connects (NetBox's `AnalyseW`). The password is WinSCP's reversible obfuscation
//! (`EncryptPassword`, keyed by the user and the host); it is read back and kept as the plugin keeps its own
//! (`secret`). NetBox is GPL: its format is read, no code of it taken.

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::secret;
use crate::session::{Encryption, Protocol, Session};

/// A session the file holds: its whole name (NetBox's folders joined by `/`) and its settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub name: String,
    pub session: Session,
}

/// WinSCP's keys taken into the session's own fields, or read for its secrets: not kept among the
/// other keys.
const TAKEN: [&str; 17] = [
    "Version",
    "HostName",
    "PortNumber",
    "UserName",
    "FSProtocol",
    "Ftps",
    "PublicKeyFile",
    "Password",
    "PasswordPlain",
    "ProxyPassword",
    "ProxyPasswordEnc",
    "TunnelPassword",
    "TunnelPasswordPlain",
    "EncryptKey",
    "EncryptKeyPlain",
    "NewPassword",
    "ChangePassword",
];

/// WinSCP's `PWALG_SIMPLE_MAGIC` and `PWALG_SIMPLE_FLAG`, and its versions of the format.
const MAGIC: u8 = 0xA3;
const FLAG: u8 = 0xFF;
const INTERNAL: u8 = 0x00;
const INTERNAL2: u8 = 0x02;
/// WinSCP's `CONST_BOM`: UTF-8's byte order mark.
const BOM: &[u8] = b"\xEF\xBB\xBF";

/// Whether `text` is one of NetBox's session files (NetBox's `AnalyseW`: XML with its root).
pub fn is_netbox_text(text: &str) -> bool {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    text.starts_with("<?xml") && text.contains("<NetBox")
}

/// The sessions of a NetBox file's `text`, in its order; none when it holds none.
pub fn read(text: &str) -> Vec<Imported> {
    elements(text)
        .into_iter()
        .map(|(name, values)| Imported {
            name: unmunged(&name),
            session: session_of(&values),
        })
        .collect()
}

/// Each `<Session name="...">` with its elements' names and texts (an entity reference within a text
/// as `webdav_xml` reads it).
fn elements(text: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut reader = Reader::from_str(text);
    let mut found = Vec::new();
    let mut current: Option<(String, Vec<(String, String)>)> = None;
    let mut element: Option<String> = None;
    let mut value = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(start)) => {
                let tag = start.name().as_ref().to_string();
                value.clear();
                if tag == "Session" {
                    let name = (start.attributes().flatten())
                        .find(|attribute| attribute.key.as_ref() == "name")
                        .map(|attribute| attribute.value.to_string())
                        .unwrap_or_default();
                    current = Some((name, Vec::new()));
                } else if current.is_some() {
                    element = Some(tag);
                }
            }
            Ok(Event::Text(part)) => value.push_str(&part.into_inner()),
            Ok(Event::GeneralRef(reference)) => {
                value.push_str(&crate::webdav_xml::entity(&reference.into_inner()));
            }
            Ok(Event::End(end)) => {
                if end.name().as_ref() == "Session" {
                    found.extend(current.take());
                } else if let (Some(tag), Some((_, values))) = (element.take(), current.as_mut()) {
                    values.push((tag, unmunged(&std::mem::take(&mut value))));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    found
}

/// The session NetBox's values make: the protocol, the address and the login in their fields, the
/// passwords read back and kept, every other single-line setting under its WinSCP name (the plugin's
/// other tabs read them so), a flag as `1` / `0`.
fn session_of(values: &[(String, String)]) -> Session {
    let value = |key: &str| {
        (values.iter())
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    };
    let host = value("HostName").unwrap_or_default().to_string();
    let user = value("UserName").unwrap_or_default().to_string();
    let (protocol, scp_fallback) = protocol_of(value("FSProtocol").unwrap_or("SFTP"));
    let mut session = Session {
        protocol,
        scp_fallback,
        encryption: encryption_of(value("Ftps").unwrap_or("0")),
        port: (value("PortNumber").and_then(|port| port.trim().parse().ok())).unwrap_or(22),
        private_key: value("PublicKeyFile").unwrap_or_default().to_string(),
        password: password(
            value("PasswordPlain"),
            value("Password"),
            &(user.clone() + &host),
        ),
        host,
        user,
        other: Vec::new(),
    };
    for (key, text) in values {
        if TAKEN.contains(&key.as_str()) || text.contains(['\n', '\r']) {
            continue;
        }
        let text = match text.as_str() {
            "true" => "1",
            "false" => "0",
            other => other,
        };
        session.other.push((key.clone(), text.to_string()));
    }
    let proxy_key = format!(
        "{}{}",
        value("ProxyUsername").unwrap_or_default(),
        value("ProxyHost").unwrap_or_default()
    );
    let proxy = password(
        value("ProxyPassword"),
        value("ProxyPasswordEnc"),
        &proxy_key,
    );
    let tunnel_key = format!(
        "{}{}",
        value("TunnelUserName").unwrap_or_default(),
        value("TunnelHostName").unwrap_or_default()
    );
    let tunnel = password(
        value("TunnelPasswordPlain"),
        value("TunnelPassword"),
        &tunnel_key,
    );
    for (key, plain) in [("ProxyPassword", proxy), ("TunnelPassword", tunnel)] {
        if let Some(kept) = (!plain.is_empty())
            .then(|| secret::keep(&plain).ok())
            .flatten()
        {
            session.other.push((key.to_string(), kept));
        }
    }
    session
}

/// WinSCP's `FSProtocolNames`: `SCP`, `SFTP (SCP)` (SFTP with SCP fallback), `SFTP`, `FTP`, `WebDAV`, `S3`.
fn protocol_of(name: &str) -> (Protocol, bool) {
    match name.trim() {
        "SCP" => (Protocol::Scp, false),
        "SFTP (SCP)" => (Protocol::Sftp, true),
        "FTP" => (Protocol::Ftp, false),
        "WebDAV" => (Protocol::WebDav, false),
        "S3" => (Protocol::S3, false),
        _ => (Protocol::Sftp, false),
    }
}

/// WinSCP's `TFtps`: none, implicit, explicit SSL, explicit TLS.
fn encryption_of(value: &str) -> Encryption {
    match value.trim() {
        "1" => Encryption::Implicit,
        "2" | "3" => Encryption::Explicit,
        _ => Encryption::None,
    }
}

/// A password as NetBox keeps it: the plain one when given, else the obfuscated one read back with
/// `key` (the user and the host, as WinSCP keys it); empty when there is none or it is not readable.
fn password(plain: Option<&str>, obfuscated: Option<&str>, key: &str) -> String {
    if let Some(plain) = plain.filter(|plain| !plain.is_empty()) {
        return plain.to_string();
    }
    obfuscated
        .and_then(|text| deobfuscated(text, key))
        .unwrap_or_default()
}

/// WinSCP's `DecryptPassword`: each byte two hex digits, `!(byte ^ 0xA3)`; a flag `0xFF` and a version
/// (its length in one byte, or in two), else the first byte the length; a count of filler bytes, the
/// password's bytes, then (with the flag) the key before the password, which must match.
pub fn deobfuscated(text: &str, key: &str) -> Option<String> {
    let mut bytes = (text.trim().as_bytes().chunks(2)).map(|pair| {
        let digits = std::str::from_utf8(pair).ok()?;
        let byte = u8::from_str_radix(digits, 16).ok()?;
        Some(!(byte ^ MAGIC))
    });
    let mut next = || bytes.next().flatten();
    let flag = next()?;
    let length = if flag == FLAG {
        match next()? {
            INTERNAL => usize::from(next()?),
            INTERNAL2 => (usize::from(next()?) << 8) + usize::from(next()?),
            _ => return None,
        }
    } else {
        usize::from(flag)
    };
    let filler = next()?;
    for _ in 0..filler {
        next()?;
    }
    let plain: Vec<u8> = (0..length).map(|_| next()).collect::<Option<_>>()?;
    let plain = String::from_utf8(plain).ok()?;
    if flag != FLAG {
        return Some(plain);
    }
    plain.strip_prefix(key).map(str::to_string)
}

/// WinSCP's `UnMungeStr` (a session's name and every text in NetBox's storage, written by `MungeStr`): `%XX`
/// the byte it names, UTF-8 behind the BOM `MungeStr` puts before a text with letters beyond ASCII.
fn unmunged(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let byte = (bytes[at] == b'%')
            .then(|| bytes.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match byte {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    let text = out.strip_prefix(BOM).unwrap_or(&out);
    String::from_utf8_lossy(text).into_owned()
}

#[cfg(test)]
#[path = "netbox_file_tests.rs"]
mod tests;
