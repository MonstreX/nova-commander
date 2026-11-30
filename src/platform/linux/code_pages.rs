//! Code pages on Linux (S7, ADR-0031) as far2l has them (WinPort's `APIStringCodepages.cpp`: its
//! behaviour, none of its code): the ANSI and OEM code pages are Windows' legacy ones of the user's
//! locale (`LC_ALL`, else `LC_CTYPE`, else `LANG`: "ru_RU.UTF-8" has 1251 and 866), far2l's 1251 and
//! 866 for a locale that names none ("C", "POSIX", "C.UTF-8"); the bytes of a single-byte code page are
//! read by the program's tables (`code_page_tables`), of a Chinese, Japanese or Korean one and UTF-8 by
//! `encoding_rs`.

use std::sync::OnceLock;

use encoding_rs::{BIG5, EUC_KR, EncoderResult, Encoding, GB18030, GBK, SHIFT_JIS, UTF_8};

use super::code_page_tables::{LOCALE_PAGES, SINGLE_BYTE_PAGES};
use crate::platform::locale::CodePageInfo;

/// far2l's (OEM, ANSI) code pages for a locale it does not know.
const UNKNOWN_LOCALE: (u32, u32) = (866, 1251);

/// The code pages `encoding_rs` reads: number, name (Windows'), longest character in bytes.
const MULTI_BYTE_PAGES: [(u32, &str, u32); 6] = [
    (932, "ANSI/OEM - Japanese Shift-JIS", 2),
    (936, "ANSI/OEM - Simplified Chinese GBK", 2),
    (949, "ANSI/OEM - Korean", 2),
    (950, "ANSI/OEM - Traditional Chinese Big5", 2),
    (54936, "GB18030 Simplified Chinese (4 Byte)", 4),
    (65001, "UTF-8", 4),
];

/// A multi-byte page's encoding and its longest character.
fn multi_byte(code_page: u32) -> Option<(&'static Encoding, usize)> {
    let encoding = match code_page {
        932 => SHIFT_JIS,
        936 => GBK,
        949 => EUC_KR,
        950 => BIG5,
        54936 => GB18030,
        65001 => UTF_8,
        _ => return None,
    };
    let (_, _, longest) = MULTI_BYTE_PAGES.iter().find(|page| page.0 == code_page)?;
    Some((encoding, usize::try_from(*longest).ok()?))
}

/// The code pages the port reads, by their numbers (Windows' `InstalledCodepages` there).
pub fn installed_code_pages() -> &'static [CodePageInfo] {
    static INSTALLED: OnceLock<Vec<CodePageInfo>> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let single = SINGLE_BYTE_PAGES.iter().map(|page| CodePageInfo {
            id: page.id,
            name: page.name.to_string(),
            max_char_size: 1,
        });
        let multi = MULTI_BYTE_PAGES
            .iter()
            .map(|&(id, name, longest)| CodePageInfo {
                id,
                name: name.to_string(),
                max_char_size: longest,
            });
        let mut pages: Vec<CodePageInfo> = single.chain(multi).collect();
        pages.sort_by_key(|page| page.id);
        pages
    })
}

/// The ANSI code page of the user's locale (far2l's `GetACP`).
pub fn ansi_code_page() -> u32 {
    locale_pages().1
}

/// The OEM code page of the user's locale (far2l's `GetOEMCP`).
pub fn oem_code_page() -> u32 {
    locale_pages().0
}

/// The locale's (OEM, ANSI) code pages, told once as far2l tells them.
fn locale_pages() -> (u32, u32) {
    static PAGES: OnceLock<(u32, u32)> = OnceLock::new();
    *PAGES.get_or_init(|| pages_of_locale(&user_locale(|name| std::env::var(name).ok())))
}

/// The locale of the characters as the C library's `setlocale(LC_CTYPE, "")` takes it: the first of
/// `LC_ALL`, `LC_CTYPE` and `LANG` that is set and not empty.
fn user_locale(var: impl Fn(&str) -> Option<String>) -> String {
    (["LC_ALL", "LC_CTYPE", "LANG"].iter())
        .find_map(|name| var(name).filter(|value| !value.is_empty()))
        .unwrap_or_default()
}

/// Windows' (OEM, ANSI) code pages of `locale` ("ru_RU.UTF-8", "de_DE@euro"): its language and region's,
/// else its language's; far2l's for a locale none of them names.
fn pages_of_locale(locale: &str) -> (u32, u32) {
    let name = locale.split(['.', '@']).next().unwrap_or_default();
    let language = name.split('_').next().unwrap_or_default();
    let found = |wanted: &str| {
        (LOCALE_PAGES.iter())
            .find(|(_, _, names)| !wanted.is_empty() && names.contains(&wanted))
            .map(|&(oem, ansi, _)| (oem, ansi))
    };
    found(name)
        .or_else(|| found(language))
        .unwrap_or(UNKNOWN_LOCALE)
}

/// The characters of each single-byte page's bytes 0x80 to 0xFF, in `SINGLE_BYTE_PAGES`' order.
fn high_halves() -> &'static [Vec<char>] {
    static HALVES: OnceLock<Vec<Vec<char>>> = OnceLock::new();
    HALVES.get_or_init(|| {
        (SINGLE_BYTE_PAGES.iter())
            .map(|page| page.high.chars().collect())
            .collect()
    })
}

/// A single-byte page's characters for 0x80 to 0xFF.
fn single_byte(code_page: u32) -> Option<&'static [char]> {
    let at = (SINGLE_BYTE_PAGES.iter()).position(|page| page.id == code_page)?;
    high_halves().get(at).map(Vec::as_slice)
}

/// `bytes` in `code_page` as text and how many of them it took: all when `last`, else up to the end of
/// the last whole character. UTF-16 is not decoded here; a code page the port has no table of is
/// read as UTF-8.
pub fn decode_page(code_page: u32, bytes: &[u8], last: bool) -> (String, usize) {
    if let Some(high) = single_byte(code_page) {
        let text = bytes.iter().map(|&byte| single_char(high, byte)).collect();
        return (text, bytes.len());
    }
    let (encoding, longest) = multi_byte(code_page).unwrap_or((UTF_8, 4));
    let whole = if last {
        bytes.len()
    } else {
        whole_characters(encoding, longest, bytes)
    };
    let (text, _) = encoding.decode_without_bom_handling(&bytes[..whole]);
    (text.into_owned(), whole)
}

fn single_char(high: &[char], byte: u8) -> char {
    match byte.checked_sub(0x80) {
        None => char::from(byte),
        Some(at) => high
            .get(usize::from(at))
            .copied()
            .unwrap_or(char::REPLACEMENT_CHARACTER),
    }
}

/// How many of `bytes` are whole characters: the longest start of them that reads with no fault, a cut
/// of less than a character; all of them when no such cut reads (a fault before the end).
fn whole_characters(encoding: &'static Encoding, longest: usize, bytes: &[u8]) -> usize {
    for cut in 0..longest.min(bytes.len() + 1) {
        let start = &bytes[..bytes.len() - cut];
        if (encoding.decode_without_bom_handling_and_without_replacement(start)).is_some() {
            return start.len();
        }
    }
    bytes.len()
}

/// `text` in `code_page` (not UTF-16); a character it has not is its `?`, as Windows' default
/// character. A code page the port has no table of is written as UTF-8.
pub fn encode_page(code_page: u32, text: &str) -> Vec<u8> {
    if let Some(high) = single_byte(code_page) {
        return encode_single(high, text);
    }
    match multi_byte(code_page) {
        Some((encoding, _)) => encode_multi(encoding, text),
        None => text.as_bytes().to_vec(),
    }
}

fn encode_single(high: &[char], text: &str) -> Vec<u8> {
    let mut bytes_of: Vec<(char, u8)> = high.iter().copied().zip(0x80..=u8::MAX).collect();
    bytes_of.sort_unstable();
    (text.chars())
        .map(|ch| match u8::try_from(ch) {
            Ok(byte) if byte.is_ascii() => byte,
            _ => (bytes_of.binary_search_by_key(&ch, |&(known, _)| known))
                .map_or(b'?', |at| bytes_of[at].1),
        })
        .collect()
}

fn encode_multi(encoding: &'static Encoding, text: &str) -> Vec<u8> {
    let mut encoder = encoding.new_encoder();
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text;
    loop {
        let room = (encoder.max_buffer_length_from_utf8_without_replacement(rest.len()))
            .unwrap_or(rest.len());
        bytes.reserve(room.max(4));
        let (result, read) =
            encoder.encode_from_utf8_to_vec_without_replacement(rest, &mut bytes, true);
        rest = &rest[read..];
        match result {
            EncoderResult::InputEmpty => return bytes,
            EncoderResult::OutputFull => {}
            EncoderResult::Unmappable(_) => bytes.push(b'?'),
        }
    }
}

#[cfg(test)]
#[path = "code_pages_tests.rs"]
mod tests;
