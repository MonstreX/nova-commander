//! Locale and text on every OS but Windows: the user's formats as `std` gives none (Linux's locale:
//! review D10), no folding for the fuzzy search but Linux's (`platform/linux/fuzzy.rs`; the code pages:
//! `code_pages`).

#[cfg(not(target_os = "linux"))]
use super::super::locale::{DateFormat, DigitGroups, NumberFormat};

#[cfg(not(target_os = "linux"))]
pub fn date_format() -> DateFormat {
    DateFormat::default()
}

/// The short name of `month` (1 .. 12), English as FAR's for a system that names none.
pub fn month_name(month: u16) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let at = usize::from(month.clamp(1, 12)) - 1;
    MONTHS[at].to_string()
}

#[cfg(not(target_os = "linux"))]
pub fn number_format() -> NumberFormat {
    NumberFormat::default()
}

#[cfg(not(target_os = "linux"))]
pub fn digit_groups() -> DigitGroups {
    DigitGroups::default()
}

/// The user's locale as the environment names it (`LC_ALL`, `LC_MESSAGES`, `LANG`: the first set),
/// for the interface's language (far2l's `ru_RU`).
pub fn user_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.trim().is_empty())
        .unwrap_or_default()
}

pub fn two_digit_year_max() -> u32 {
    2049
}

/// Unix has no OEM code page: a program's output is the locale's, UTF-8 as far2l takes it (review E15,
/// recorded).
pub fn decode_oem(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn take_locale_change() -> bool {
    false
}

/// FAR's fuzzy search folds nothing here until the port (Linux: `platform/linux/fuzzy.rs`).
#[cfg(not(target_os = "linux"))]
pub fn fuzzy_fold(text: &str) -> String {
    text.to_string()
}
