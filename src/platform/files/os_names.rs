//! Names as text, and back, without a byte lost (review of the Linux implementation A5). A Unix name is
//! bytes, not always UTF-8: shown lossily (`a\xFF` as `a\u{FFFD}`), it was acted on as a sibling named
//! so. far2l's escaping (`utils/src/WideMB.cpp`, `UtfDefines.h`'s `WCHAR_ESCAPING`) keeps it: a byte that
//! is no part of valid UTF-8 is U+E5CA (in the private use area) and its two lowercase hex digits; the
//! way back undoes it, so every name the panels show is the one the system is asked for. Unlike far2l a
//! U+E5CA of the name itself is not doubled: text that is valid UTF-8 stays as it is, so a path made of
//! names already as text is the same text again (far2l keeps names and paths as text throughout; here
//! the OS paths meet them). The way back takes only what escaping makes (stage review R7L.14, finding 1):
//! a run of escapes of bytes from 0x80 that are no UTF-8 together. A name's own U+E5CA before `2f`
//! (`/`), `2e` (`.`), `3b` (`;`) or any ASCII stays text, so no name leaves its folder nor ends a shell
//! word. What is left: a name holding the escapes of bytes that are no UTF-8 is taken for those bytes
//! (one more name in the same folder). Windows' names are UTF-16 already: taken as they are.

use std::borrow::Cow;
use std::ffi::OsStr;
use std::path::Path;

/// far2l's `WCHAR_ESCAPING`.
#[cfg(any(unix, test))]
const ESCAPE: char = '\u{E5CA}';

/// A name (or a whole path) as text, its bytes that are no UTF-8 escaped.
pub fn name_text(name: &OsStr) -> Cow<'_, str> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        escaped(name.as_bytes())
    }
    #[cfg(not(unix))]
    {
        name.to_string_lossy()
    }
}

/// `to_string_lossy` that keeps every byte: a name or a path as the panels show it and as it comes
/// back (`name_text`, `path_text`).
pub trait AsText {
    fn text(&self) -> Cow<'_, str>;
}

impl AsText for OsStr {
    fn text(&self) -> Cow<'_, str> {
        name_text(self)
    }
}

impl AsText for Path {
    fn text(&self) -> Cow<'_, str> {
        path_text(self)
    }
}

/// A path as text: [`name_text`] of the whole.
pub fn path_text(path: &Path) -> Cow<'_, str> {
    name_text(path.as_os_str())
}

/// The system's name `text` stands for: [`name_text`] undone.
pub fn os_name(text: &str) -> Cow<'_, OsStr> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        match unescaped(text) {
            Cow::Borrowed(bytes) => Cow::Borrowed(OsStr::from_bytes(bytes)),
            Cow::Owned(bytes) => Cow::Owned(std::ffi::OsString::from_vec(bytes)),
        }
    }
    #[cfg(not(unix))]
    {
        Cow::Borrowed(OsStr::new(text))
    }
}

/// The system's path `text` stands for.
pub fn os_path(text: &str) -> Cow<'_, Path> {
    match os_name(text) {
        Cow::Borrowed(name) => Cow::Borrowed(Path::new(name)),
        Cow::Owned(name) => Cow::Owned(name.into()),
    }
}

/// The path the system's bytes name (what a Unix shell's `pwd` printed).
pub fn path_of_bytes(bytes: &[u8]) -> std::path::PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Path::new(OsStr::from_bytes(bytes)).to_path_buf()
    }
    #[cfg(not(unix))]
    {
        std::path::PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
    }
}

/// The bytes a text stands for, as the system takes them (a command line for a Unix shell).
pub fn os_bytes(text: &str) -> Cow<'_, [u8]> {
    #[cfg(unix)]
    {
        unescaped(text)
    }
    #[cfg(not(unix))]
    {
        Cow::Borrowed(text.as_bytes())
    }
}

/// The bytes as text: valid UTF-8 as it is, every other byte escaped.
#[cfg(any(unix, test))]
fn escaped(bytes: &[u8]) -> Cow<'_, str> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let mut text = String::with_capacity(bytes.len() + 8);
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        for byte in chunk.invalid() {
            text.push(ESCAPE);
            text.push_str(&format!("{byte:02x}"));
        }
    }
    Cow::Owned(text)
}

/// far2l's `Wide2MB`, taking only what [`escaped`] makes: a run of U+E5CA and two lowercase hex digits
/// of a byte from 0x80 is those bytes when they escape back to that very run (no UTF-8 among them);
/// anything else (an ASCII byte's escape, a lone U+E5CA, bytes that would be UTF-8) stays text.
#[cfg(any(unix, test))]
fn unescaped(text: &str) -> Cow<'_, [u8]> {
    if !text.contains(ESCAPE) {
        return Cow::Borrowed(text.as_bytes());
    }
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(ESCAPE) {
        bytes.extend_from_slice(&rest.as_bytes()[..at]);
        rest = &rest[at..];
        let (run, length) = escape_run(rest);
        if run.is_empty() {
            let mut own = [0; 4];
            bytes.extend_from_slice(ESCAPE.encode_utf8(&mut own).as_bytes());
            rest = &rest[ESCAPE.len_utf8()..];
            continue;
        }
        if escaped(&run) == rest[..length] {
            bytes.extend_from_slice(&run);
        } else {
            bytes.extend_from_slice(&rest.as_bytes()[..length]);
        }
        rest = &rest[length..];
    }
    bytes.extend_from_slice(rest.as_bytes());
    Cow::Owned(bytes)
}

/// The bytes of the escapes `text` starts with (each U+E5CA and two lowercase hex digits of a byte from
/// 0x80) and the length of text they take.
#[cfg(any(unix, test))]
fn escape_run(text: &str) -> (Vec<u8>, usize) {
    let mut run = Vec::new();
    let mut length = 0;
    while let Some(after) = text[length..].strip_prefix(ESCAPE) {
        let byte = after
            .get(..2)
            .filter(|digits| {
                digits
                    .bytes()
                    .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'))
            })
            .and_then(|digits| u8::from_str_radix(digits, 16).ok())
            .filter(|byte| *byte >= 0x80);
        let Some(byte) = byte else {
            break;
        };
        run.push(byte);
        length += ESCAPE.len_utf8() + 2;
    }
    (run, length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_stays_as_it_is_and_other_bytes_are_escaped_as_far2l_does() {
        assert!(matches!(
            escaped("мой файл.txt".as_bytes()),
            Cow::Borrowed(_)
        ));
        assert_eq!(escaped(b"a\xFFb"), "a\u{E5CA}ffb");
        assert_eq!(escaped(b"\xC3"), "\u{E5CA}c3", "a cut sequence");
        assert_eq!(escaped("x\u{E5CA}y".as_bytes()), "x\u{E5CA}y");
    }

    #[test]
    fn every_name_comes_back_byte_for_byte() {
        let names: [&[u8]; 6] = [
            b"plain",
            b"a\xFF",
            b"\xFF\xFE\xC3",
            "x\u{E5CA}y".as_bytes(),
            "\u{E5CA}\u{E5CA}".as_bytes(),
            b"caf\xE9 \xD0\x9F",
        ];
        for name in names {
            assert_eq!(&*unescaped(&escaped(name)), name, "{name:?}");
        }
    }

    /// A path made of names already as text is that text again: nothing is escaped twice (Ctrl+F of
    /// `a\xFF` gave the shell U+E5CA and `ff` when it was).
    #[test]
    fn text_made_of_text_stays_the_same() {
        let once = escaped(b"/tmp/a\xFF");
        assert_eq!(escaped(once.as_bytes()), once);
        assert_eq!(&*unescaped(&escaped(once.as_bytes())), b"/tmp/a\xFF");
    }

    #[test]
    fn a_lone_escape_or_capital_hex_stays_text() {
        assert_eq!(&*unescaped("a\u{E5CA}"), "a\u{E5CA}".as_bytes());
        assert_eq!(&*unescaped("a\u{E5CA}FF"), "a\u{E5CA}FF".as_bytes());
        assert_eq!(&*unescaped("a\u{E5CA}g1"), "a\u{E5CA}g1".as_bytes());
    }

    /// Stage review R7L.14, finding 1: a name of valid UTF-8 holding escapes of ASCII bytes would have
    /// become `/home/me`, `..` or `a;id` (a folder left, a command run); escapes of bytes that make
    /// UTF-8 (`é`) are no escaping's either. All stay text.
    #[test]
    fn only_what_escaping_makes_is_undone() {
        for name in [
            "\u{E5CA}2fhome\u{E5CA}2fme",
            "\u{E5CA}2e\u{E5CA}2e",
            "a\u{E5CA}3bid",
            "x\u{E5CA}20\u{E5CA}7csh",
            "caf\u{E5CA}c3\u{E5CA}a9",
            "\u{E5CA}00",
        ] {
            assert_eq!(&*unescaped(name), name.as_bytes(), "{name:?}");
        }
        assert_eq!(&*unescaped("a\u{E5CA}ff\u{E5CA}2f"), b"a\xFF\xEE\x97\x8A2f");
        assert_eq!(&*unescaped("\u{E5CA}ff\u{E5CA}fe/b"), b"\xFF\xFE/b");
    }

    #[cfg(unix)]
    #[test]
    fn a_path_goes_to_text_and_back() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(OsStr::from_bytes(b"/tmp/a\xFF/b"));
        let text = path_text(path);
        assert_eq!(text, "/tmp/a\u{E5CA}ff/b");
        assert_eq!(os_path(&text), path);
    }
}
