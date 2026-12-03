//! A server's names as its plugin's transfer settings change them (ADR-0037; WinSCP's `ChangeFileName`,
//! `Common.cpp` `ValidLocalFileName`, `RestoreChars`, `IsReservedName`): the case, and the characters a
//! Windows name cannot hold written `%XX` coming down and read back going up, with WinSCP's trailing
//! space or dot and reserved names.

use crate::vfs::transfer_settings::{NameCase, TransferSettings};

/// WinSCP's `LocalInvalidChars`.
const LOCAL_INVALID: &str = "/\\:*?\"<>|";
/// WinSCP's `TokenPrefix`: the invalid characters and itself are its tokens.
const TOKEN: char = '%';
/// Windows' reserved names (WinSCP's `IsReservedName`).
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// WinSCP's `ChangeFileName` without the copy dialog's mask: the case changed, a download's name written
/// as Windows takes it and an upload's read back. A downloaded name that would not be one item of its
/// folder on the disk is replaced whatever the setting says.
pub(super) fn target_name(name: &str, settings: &TransferSettings, download: bool) -> String {
    let name = change_case(name, settings.name_case);
    match (settings.replace_invalid, download) {
        (false, true) if walks_out(&name) => valid_local_file_name(&name),
        (false, _) => name,
        (true, true) => valid_local_file_name(&name),
        (true, false) => restore_chars(&name),
    }
}

/// A server's name copied to a server: only its case changed - neither side is Windows', so nothing is
/// written as Windows takes it or read back (U5 hardening: `a%3Ab` became `a:b`).
pub(super) fn between_servers(name: &str, settings: &TransferSettings) -> String {
    change_case(name, settings.name_case)
}

/// WinSCP's case of `ChangeFileName`: `ncLowerCaseShort` lowers an upper case 8.3 name only.
fn change_case(name: &str, case: NameCase) -> String {
    match case {
        NameCase::Keep => name.to_string(),
        NameCase::Upper => name.to_uppercase(),
        NameCase::Lower => name.to_lowercase(),
        NameCase::FirstUpper => {
            let mut chars = name.chars();
            match chars.next() {
                Some(first) => first
                    .to_uppercase()
                    .chain(chars.as_str().to_lowercase().chars())
                    .collect(),
                None => String::new(),
            }
        }
        NameCase::LowerShort => {
            let short = name.chars().count() <= 12
                && name.find('.').is_none_or(|dot| dot <= 8)
                && name == name.to_uppercase();
            if short {
                name.to_lowercase()
            } else {
                name.to_string()
            }
        }
    }
}

/// WinSCP's `IsReservedName`: `CON`, `NUL`, `COM1` ... with or without an extension, in any case.
fn is_reserved(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or_default();
    RESERVED.iter().any(|one| one.eq_ignore_ascii_case(base))
}

/// A token's character: `%` and two hex digits.
fn token_at(chars: &[char], at: usize) -> Option<char> {
    let hex: String = chars.get(at + 1..at + 3)?.iter().collect();
    let byte = u8::from_str_radix(&hex, 16).ok()?;
    Some(char::from(byte))
}

fn is_token_char(char: char) -> bool {
    LOCAL_INVALID.contains(char) || char == TOKEN
}

fn token(char: char) -> String {
    format!("{TOKEN}{:02X}", u32::from(char))
}

/// WinSCP's `ValidLocalFileName` with its token replacement: each character Windows refuses as `%XX`, a
/// `%` that would read as a token as `%25`, a trailing space or dot as its token, a reserved name with
/// `%00` before its extension.
fn valid_local_file_name(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut result = String::new();
    for (at, char) in chars.iter().enumerate() {
        let tokened = match *char {
            TOKEN => token_at(&chars, at).is_some_and(|one| one != '\0' && is_token_char(one)),
            other => LOCAL_INVALID.contains(other) || other == '\0',
        };
        let last = at + 1 == chars.len();
        if tokened || (last && matches!(char, ' ' | '.')) {
            result.push_str(&token(*char));
        } else {
            result.push(*char);
        }
    }
    if is_reserved(&result) {
        let at = result.find('.').unwrap_or(result.len());
        result.insert_str(at, "%00");
    }
    result
}

/// A server's name that, written as it is, would not be one item of its folder on the disk: "." or "..",
/// a drive's or a folder's separator in it.
fn walks_out(name: &str) -> bool {
    matches!(name.trim_end_matches([' ', '.']), "") || name.contains(['\\', '/', ':', '\0'])
}

/// WinSCP's `RestoreChars`: a Windows file's name as the server's, its tokens read back (a token of `/`
/// stays, no server's name holds one); `%00` of a reserved name dropped.
fn restore_chars(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut result = String::new();
    let mut at = 0;
    while at < chars.len() {
        let char = chars[at];
        let Some(decoded) = (char == TOKEN).then(|| token_at(&chars, at)).flatten() else {
            result.push(char);
            at += 1;
            continue;
        };
        let at_end = at + 3 == chars.len();
        let readable =
            is_token_char(decoded) || (at_end && (decoded == ' ' || (decoded == '.' && at > 0)));
        if decoded != '\0' && decoded != '/' && readable {
            result.push(decoded);
            at += 3;
        } else if decoded == '\0'
            && (at_end || chars.get(at + 3) == Some(&'.'))
            && reserved_without(&chars, at)
        {
            at += 3;
        } else {
            result.push(char);
            at += 1;
        }
    }
    result
}

/// The name without the token at `at` is a reserved one.
fn reserved_without(chars: &[char], at: usize) -> bool {
    let without: String = chars[..at].iter().chain(&chars[at + 3..]).collect();
    is_reserved(&without)
}

#[cfg(test)]
#[path = "server_names_tests.rs"]
mod tests;
