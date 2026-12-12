//! Locale and text Linux takes as they are: the months' names, the two-digit year, a program's output
//! as UTF-8 (Linux's own formats: `platform/linux/locale.rs`, review D10; its folding for the fuzzy
//! search: `platform/linux/fuzzy.rs`).

/// The short name of `month` (1 .. 12), English as FAR's for a system that names none.
pub fn month_name(month: u16) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let at = usize::from(month.clamp(1, 12)) - 1;
    MONTHS[at].to_string()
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
