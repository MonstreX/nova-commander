//! Dates and times as LookDBF shows and reads them (`DTs2f`, `DTstr`, `DTsf2t`, `db_use.cpp`): a format
//! of the codes `dd`, `mm`, `yyyy` or `yy`, `hh`, `mi`, `se`, `iii` (milliseconds, 1 to 3 digits; any
//! case) and other characters as they are. Visual FoxPro's binary `T` field is a Julian day and the
//! milliseconds since midnight; here the calendar is Gregorian (LookDBF counts a leap year in every
//! fourth, wrong before March 1900).

/// A part of a date's or a time's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Day,
    Month,
    Year,
    Hour,
    Minute,
    Second,
    Milli,
}

const CODES: [(&str, Unit); 7] = [
    ("dd", Unit::Day),
    ("mm", Unit::Month),
    ("yyyy", Unit::Year),
    ("hh", Unit::Hour),
    ("mi", Unit::Minute),
    ("se", Unit::Second),
    ("iii", Unit::Milli),
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(char),
    Code(Unit, usize),
}

/// A date's or a time's format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateFormat {
    parts: Vec<Part>,
}

/// A date and time; `day` 0: none (an empty field).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stamp {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub milli: u32,
}

/// The characters `text` and `code` have in common from their starts, `text`'s case aside.
fn common(text: &[char], code: &str) -> usize {
    (text.iter().zip(code.chars()))
        .take_while(|(have, want)| have.to_ascii_lowercase() == *want)
        .count()
}

impl DateFormat {
    /// The format `text` (LookDBF's `DTs2f`): a code taken where it is written whole; `yy` (or `yyy`)
    /// two digits of the year, `i` to `iii` the milliseconds' first digits.
    pub fn parse(text: &str) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let mut parts = Vec::new();
        let mut at = 0;
        while at < chars.len() {
            let rest = &chars[at..];
            let code = CODES.iter().find_map(|&(code, unit)| {
                let same = common(rest, code);
                let taken = match unit {
                    Unit::Year if same >= 2 => Some(if same == 3 { 2 } else { same }),
                    Unit::Milli if same > 0 => Some(same),
                    _ if same == code.len() => Some(same),
                    _ => None,
                };
                taken.map(|len| (unit, len))
            });
            match code {
                Some((unit, len)) => {
                    parts.push(Part::Code(unit, len));
                    at += len;
                }
                None => {
                    parts.push(Part::Text(chars[at]));
                    at += 1;
                }
            }
        }
        Self { parts }
    }

    /// The format as letters again (LookDBF's `DTf2s`).
    pub fn source(&self) -> String {
        (self.parts.iter())
            .map(|part| match part {
                Part::Text(ch) => ch.to_string(),
                Part::Code(unit, len) => {
                    let code = CODES.iter().find(|(_, u)| u == unit).map_or("", |(c, _)| c);
                    code.chars().take(*len).collect()
                }
            })
            .collect()
    }

    /// Its width in characters (LookDBF's `DTw`).
    pub fn width(&self) -> usize {
        (self.parts.iter())
            .map(|part| match part {
                Part::Text(_) => 1,
                Part::Code(_, len) => *len,
            })
            .sum()
    }

    /// `stamp` in the format (LookDBF's `DTstr`): blanks for an empty one.
    pub fn show(&self, stamp: &Stamp) -> String {
        let mut text = String::new();
        for part in &self.parts {
            match *part {
                Part::Text(ch) => text.push(ch),
                Part::Code(_, len) if stamp.day == 0 => text.extend(std::iter::repeat_n(' ', len)),
                Part::Code(unit, len) => {
                    let value = match unit {
                        Unit::Day => stamp.day,
                        Unit::Month => stamp.month,
                        Unit::Year => stamp.year,
                        Unit::Hour => stamp.hour,
                        Unit::Minute => stamp.minute,
                        Unit::Second => stamp.second,
                        Unit::Milli if len == 2 => (stamp.milli + 5) / 10,
                        Unit::Milli if len == 1 => (stamp.milli + 50) / 100,
                        Unit::Milli => stamp.milli,
                    };
                    let digits = format!("{value:0len$}");
                    text.push_str(&digits[digits.len() - len..]);
                }
            }
        }
        text
    }

    /// A field's `yyyymmddhhmmss` characters in the format (LookDBF's other `DTstr`): two digits of a
    /// year its last two, milliseconds zeros, a place past the characters a blank.
    pub fn show_digits(&self, digits: &[u8]) -> String {
        let mut text = String::new();
        for part in &self.parts {
            match *part {
                Part::Text(ch) => text.push(ch),
                Part::Code(unit, len) => {
                    let from = match unit {
                        Unit::Year if len == 2 => Some(2),
                        Unit::Year => Some(0),
                        Unit::Month => Some(4),
                        Unit::Day => Some(6),
                        Unit::Hour => Some(8),
                        Unit::Minute => Some(10),
                        Unit::Second => Some(12),
                        Unit::Milli => None,
                    };
                    for at in 0..len {
                        let ch = match from {
                            None => '0',
                            Some(from) => digits.get(from + at).map_or(' ', |&b| char::from(b)),
                        };
                        text.push(ch);
                    }
                }
            }
        }
        text
    }

    /// `text` typed in the format (LookDBF's `DTsf2t`): a year not in it 2000, two digits over 50 the
    /// 1900s, a month or a day not in it 1; none for an impossible date.
    pub fn read(&self, text: &str) -> Option<Stamp> {
        let chars: Vec<char> = text.chars().collect();
        let mut stamp = Stamp::default();
        let mut short_year = false;
        let mut at = 0;
        for part in &self.parts {
            match *part {
                Part::Text(_) => at += 1,
                Part::Code(unit, len) => {
                    let mut value = 0u32;
                    for offset in 0..len {
                        let digit = chars.get(at + offset).and_then(|ch| ch.to_digit(10));
                        value = value * 10 + digit.unwrap_or(0);
                    }
                    at += len;
                    match unit {
                        Unit::Day => stamp.day = value,
                        Unit::Month => stamp.month = value,
                        Unit::Year => {
                            stamp.year = value;
                            short_year = len == 2;
                        }
                        Unit::Hour => stamp.hour = value,
                        Unit::Minute => stamp.minute = value,
                        Unit::Second => stamp.second = value,
                        Unit::Milli => stamp.milli = value * 10u32.pow(3 - len.min(3) as u32),
                    }
                }
            }
        }
        if stamp.year == 0 {
            stamp.year = 2000;
        }
        if short_year {
            stamp.year += if stamp.year > 50 { 1900 } else { 2000 };
        }
        if stamp.month == 0 {
            stamp.month = 1;
        }
        if stamp.day == 0 {
            stamp.day = 1;
        }
        is_valid(&stamp).then_some(stamp)
    }
}

/// The days of `month` of `year`.
pub fn days_in(year: u32, month: u32) -> u32 {
    match month {
        2 if (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A possible date and time (LookDBF's `DTbad` the other way).
pub fn is_valid(stamp: &Stamp) -> bool {
    (1..=12).contains(&stamp.month)
        && (1..=days_in(stamp.year, stamp.month)).contains(&stamp.day)
        && stamp.hour <= 24
        && stamp.minute <= 59
        && stamp.second <= 59
        && stamp.milli <= 999
}

/// A date field's `yyyymmdd` (a time field's `yyyymmddhhmmss`) characters as a stamp; none when they
/// are not a date.
pub fn of_digits(digits: &[u8]) -> Option<Stamp> {
    let number = |from: usize, len: usize| -> Option<u32> {
        let text = std::str::from_utf8(digits.get(from..from + len)?).ok()?;
        text.parse().ok()
    };
    let stamp = Stamp {
        year: number(0, 4)?,
        month: number(4, 2)?,
        day: number(6, 2)?,
        hour: number(8, 2).unwrap_or(0),
        minute: number(10, 2).unwrap_or(0),
        second: number(12, 2).unwrap_or(0),
        milli: 0,
    };
    is_valid(&stamp).then_some(stamp)
}

/// Visual FoxPro's `T`: the Julian day `day` and `millis` since midnight; an empty stamp for day 0 or a
/// time past a day.
pub fn of_julian(day: u32, millis: u32) -> Stamp {
    if day == 0 {
        return Stamp::default();
    }
    // The Julian day to the Gregorian calendar (Richards' algorithm).
    let f = i64::from(day) + 1401 + (((4 * i64::from(day) + 274_277) / 146_097) * 3) / 4 - 38;
    let e = 4 * f + 3;
    let g = (e % 1461) / 4;
    let h = 5 * g + 2;
    let day_of_month = (h % 153) / 5 + 1;
    let month = (h / 153 + 2) % 12 + 1;
    let year = e / 1461 - 4716 + (12 + 2 - month) / 12;
    let Ok(year) = u32::try_from(year) else {
        return Stamp::default();
    };
    let mut stamp = Stamp {
        year,
        month: month as u32,
        day: day_of_month as u32,
        ..Stamp::default()
    };
    if millis <= 86_400_000 {
        stamp.hour = millis / 3_600_000;
        stamp.minute = millis / 60_000 % 60;
        stamp.second = millis / 1000 % 60;
        stamp.milli = millis % 1000;
    }
    stamp
}

/// A stamp's Julian day and milliseconds since midnight (Visual FoxPro's `T`).
pub fn to_julian(stamp: &Stamp) -> (u32, u32) {
    let (year, month, day) = (
        i64::from(stamp.year),
        i64::from(stamp.month),
        i64::from(stamp.day),
    );
    let a = (14 - month) / 12;
    let y = year + 4800 - a;
    let m = month + 12 * a - 3;
    let julian = day + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045;
    let millis = stamp.hour * 3_600_000 + stamp.minute * 60_000 + stamp.second * 1000 + stamp.milli;
    (u32::try_from(julian).unwrap_or(0), millis)
}

#[cfg(test)]
#[path = "dates_tests.rs"]
mod tests;
