//! Dates and numbers on Linux as far2l writes them (review of the Linux implementation D10): its
//! defaults - the day, the month, the year apart by `-`, the time by `:`, `.` before decimals - unless
//! the user's locale says otherwise (far2l's "From system": `nl_langinfo`'s `D_FMT`, `RADIXCHAR`,
//! `THOUSEP`). The locale is read apart (`newlocale` of the environment's), never set for the whole
//! process: the C libraries of the plugins keep reading numbers as "C" does.

use std::ffi::CStr;

use crate::platform::locale::{DateFormat, DateOrder, DigitGroups, NumberFormat};

/// far2l's (`datetime.hpp`'s `GetDateFormatDefault`, `GetDateSeparatorDefault`).
const FAR2L_DATES: DateFormat = DateFormat {
    order: DateOrder::DayMonthYear,
    date_separator: '-',
    time_separator: ':',
};

pub fn date_format() -> DateFormat {
    match user_locale() {
        Some(locale) => locale
            .text(libc::D_FMT)
            .map_or(FAR2L_DATES, |text| dates_of(&text)),
        None => FAR2L_DATES,
    }
}

pub fn number_format() -> NumberFormat {
    let defaults = NumberFormat::default();
    let Some(locale) = user_locale() else {
        return defaults;
    };
    let one = |item| locale.text(item).and_then(|text| single(&text));
    NumberFormat {
        decimal_separator: one(libc::RADIXCHAR).unwrap_or(defaults.decimal_separator),
        thousands_separator: one(libc::THOUSEP).unwrap_or(defaults.thousands_separator),
    }
}

/// glibc's `GROUPING` (`LC_NUMERIC << 16 | 2`), which the `libc` crate does not name.
const GROUPING: libc::nl_item = 0x10002;
/// POSIX's `CHAR_MAX` in a grouping: no more groups.
const NO_MORE_GROUPS: char = '\u{7f}';

/// How digits are grouped as the user's locale says (`GROUPING`: each byte a group's size from the
/// right, the last one going on unless it is `CHAR_MAX`); far2l's threes in "C" and POSIX.
pub fn digit_groups() -> DigitGroups {
    let grouping = user_locale().and_then(|locale| locale.text(GROUPING));
    grouping.map_or_else(DigitGroups::default, |grouping| {
        DigitGroups::parse(&grouping_text(&grouping))
    })
}

/// A POSIX grouping as Windows writes one (`3;2;0`: the last size going on), which `DigitGroups` reads.
fn grouping_text(grouping: &str) -> String {
    let stops = grouping.ends_with(NO_MORE_GROUPS);
    let mut sizes: Vec<String> = (grouping.chars())
        .filter(|&size| size != NO_MORE_GROUPS)
        .map(|size| u32::from(size).to_string())
        .collect();
    if !stops {
        sizes.push("0".to_string());
    }
    sizes.join(";")
}

/// The only character of `text`.
fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let first = chars.next()?;
    chars.next().is_none().then_some(first)
}

/// far2l's "From system": the order of the day, the month and the year in a `strftime` date format,
/// and the character after the first of them; `%D` and `%F` as they stand for.
fn dates_of(format: &str) -> DateFormat {
    let given = |order, date_separator| DateFormat {
        order,
        date_separator,
        ..FAR2L_DATES
    };
    match format {
        "%D" => return given(DateOrder::MonthDayYear, '/'),
        "%F" => return given(DateOrder::YearMonthDay, '-'),
        _ => {}
    }
    let at = |letters: &[char]| {
        (format.char_indices())
            .find(|&(at, letter)| letters.contains(&letter) && format[..at].ends_with('%'))
            .map(|(at, _)| at)
    };
    let (Some(day), Some(month), Some(year)) = (at(&['d', 'e']), at(&['m']), at(&['y', 'Y']))
    else {
        return FAR2L_DATES;
    };
    let order = if year < month && month < day {
        DateOrder::YearMonthDay
    } else if month < day {
        DateOrder::MonthDayYear
    } else {
        DateOrder::DayMonthYear
    };
    let first = day.min(month).min(year);
    let separator = format[first + 1..]
        .chars()
        .next()
        .filter(|letter| !letter.is_alphanumeric());
    given(order, separator.unwrap_or(FAR2L_DATES.date_separator))
}

/// The user's locale for dates and numbers, as the environment names it; none for "C" and POSIX,
/// where far2l's own formats stand.
fn user_locale() -> Option<Locale> {
    let named = ["LC_ALL", "LC_TIME", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))?;
    if is_plain(&named) {
        return None;
    }
    let mask = libc::LC_TIME_MASK | libc::LC_NUMERIC_MASK;
    // SAFETY: an empty name asks for the environment's locale; a null base makes a new one.
    let handle = unsafe { libc::newlocale(mask, c"".as_ptr(), std::ptr::null_mut()) };
    // Made only for a locale there is: one made of null would be freed as one (`then_some` makes its
    // value whatever the test says).
    (!handle.is_null()).then(|| Locale(handle))
}

/// "C", "POSIX" and "C.UTF-8": the C library's own.
fn is_plain(name: &str) -> bool {
    let base = name.split(['.', '@']).next().unwrap_or(name);
    matches!(base, "C" | "POSIX")
}

/// A locale made apart; freed when dropped.
struct Locale(libc::locale_t);

impl Locale {
    fn text(&self, item: libc::nl_item) -> Option<String> {
        // SAFETY: the locale lives; the text is the library's, copied before the locale goes.
        let text = unsafe { libc::nl_langinfo_l(item, self.0) };
        if text.is_null() {
            return None;
        }
        // SAFETY: a NUL-terminated string of the library's, valid while the locale is.
        let text = unsafe { CStr::from_ptr(text) };
        Some(text.to_string_lossy().into_owned()).filter(|text| !text.is_empty())
    }
}

impl Drop for Locale {
    fn drop(&mut self) {
        // SAFETY: made by `newlocale`, freed once.
        unsafe { libc::freelocale(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_s_date_format_gives_its_order_and_separator() {
        let read = |format: &str| {
            let dates = dates_of(format);
            (dates.order, dates.date_separator)
        };
        assert_eq!(read("%d.%m.%Y"), (DateOrder::DayMonthYear, '.'), "ru_RU");
        assert_eq!(read("%m/%d/%Y"), (DateOrder::MonthDayYear, '/'), "en_US");
        assert_eq!(read("%Y-%m-%d"), (DateOrder::YearMonthDay, '-'), "sv_SE");
        assert_eq!(read("%d/%m/%y"), (DateOrder::DayMonthYear, '/'), "en_GB");
        assert_eq!(read("%D"), (DateOrder::MonthDayYear, '/'));
        assert_eq!(read("%F"), (DateOrder::YearMonthDay, '-'));
        assert_eq!(
            read("%x"),
            (DateOrder::DayMonthYear, '-'),
            "far2l's when unread"
        );
        assert_eq!(dates_of("%e.%m.%Y").time_separator, ':');
    }

    /// Whatever locale the environment names (installed or not), the formats are read or far2l's stand.
    #[test]
    fn the_environment_s_locale_is_read_or_far2l_s_formats_stand() {
        let dates = date_format();
        assert_eq!(dates.time_separator, ':');
        let numbers = number_format();
        assert_ne!(numbers.decimal_separator, numbers.thousands_separator);
    }

    /// A locale's grouping as `DigitGroups` reads it: threes going on (most), India's three then twos, a
    /// single group, none.
    #[test]
    fn a_locale_s_grouping_is_read_as_windows_writes_it() {
        assert_eq!(grouping_text("\u{3}"), "3;0");
        assert_eq!(grouping_text("\u{3}\u{2}"), "3;2;0");
        assert_eq!(grouping_text("\u{3}\u{7f}"), "3");
        let indian = DigitGroups::parse(&grouping_text("\u{3}\u{2}"));
        assert_eq!(indian, DigitGroups::parse("3;2;0"));
        let _ = digit_groups();
    }

    #[test]
    fn c_and_posix_keep_far2l_s_formats() {
        assert!(is_plain("C") && is_plain("C.UTF-8") && is_plain("POSIX"));
        assert!(!is_plain("ru_RU.UTF-8") && !is_plain("en_US"));
        assert_eq!(single("."), Some('.'));
        assert_eq!(single(""), None);
        assert_eq!(single("ab"), None);
    }
}
