//! Code pages on every OS but Windows and Linux: none installed, every page read and written as
//! UTF-8, Windows' Western numbers for the lists that name ANSI and OEM.

use super::super::locale::CodePageInfo;

pub fn ansi_code_page() -> u32 {
    1252
}

pub fn oem_code_page() -> u32 {
    437
}

pub fn installed_code_pages() -> &'static [CodePageInfo] {
    &[]
}

pub fn decode_page(_code_page: u32, bytes: &[u8], _last: bool) -> (String, usize) {
    (String::from_utf8_lossy(bytes).into_owned(), bytes.len())
}

pub fn encode_page(_code_page: u32, text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}
