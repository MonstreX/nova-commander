//! Numbers as LookDBF reads and writes them (`a_i64`, `i64_a`, `a_dbl`, `Get64`, `GetDouble`): a
//! decimal number as an integer scaled by its decimals, written right-aligned with its point, and C's
//! `%g` for a `B` (double) field.

/// `text`'s number scaled by `decimals` digits (`"12.35"`, 3: 12350): blanks first, a sign, digits and
/// one point; a digit past `decimals` dropped; `default` for no number at all (LookDBF's `a_i64`).
pub fn scaled(text: &str, default: i64, decimals: u32) -> i64 {
    let mut value: i64 = 0;
    let mut sign = 1;
    let mut left = decimals;
    let mut point = false;
    let mut started = false;
    for ch in text.chars() {
        if !started {
            if ch == ' ' {
                continue;
            }
            started = true;
            match ch {
                '+' => continue,
                '-' => {
                    sign = -1;
                    continue;
                }
                '.' => {
                    point = true;
                    continue;
                }
                _ => {}
            }
        }
        if ch == '.' {
            if point {
                break;
            }
            point = true;
            continue;
        }
        let Some(digit) = ch.to_digit(10) else {
            break;
        };
        if point {
            if left == 0 {
                return value * sign;
            }
            left -= 1;
        }
        value = value.saturating_mul(10).saturating_add(i64::from(digit));
    }
    if !started {
        return default;
    }
    for _ in 0..left {
        value = value.saturating_mul(10);
    }
    value * sign
}

/// `value` (scaled by `decimals` digits) as text at least `width` wide, right-aligned (LookDBF's
/// `i64_a`): `-123.4500`.
pub fn unscaled(value: i64, width: usize, decimals: u32) -> String {
    let digits = value.unsigned_abs().to_string();
    let decimals = decimals as usize;
    let mut text = String::new();
    if value < 0 {
        text.push('-');
    }
    if decimals == 0 {
        text.push_str(&digits);
    } else {
        let padded = format!("{digits:0>width$}", width = decimals + 1);
        let (whole, part) = padded.split_at(padded.len() - decimals);
        text.push_str(whole);
        text.push('.');
        text.push_str(part);
    }
    format!("{text:>width$}")
}

/// A number field's characters as LookDBF's `Get64` reads them: its digits as one integer, a point
/// moving them by the field's `decimals` (so `"1.5"` in a field of 2 decimals is 150).
pub fn field_scaled(bytes: &[u8], decimals: u8) -> i64 {
    let len = bytes.len() as i64;
    let mut value: i64 = 0;
    let mut sign = 1;
    let mut shift: i64 = 0;
    for (at, &byte) in bytes.iter().enumerate() {
        match byte {
            b' ' | b'+' => continue,
            b'-' => sign = -1,
            b'.' => shift = i64::from(decimals) - len + at as i64 + 1,
            b'0'..=b'9' => {
                value = value
                    .saturating_mul(10)
                    .saturating_add(i64::from(byte - b'0'))
            }
            _ => break,
        }
    }
    for _ in 0..shift.max(0) {
        value = value.saturating_mul(10);
    }
    value * sign
}

/// A number field's characters as a double (LookDBF's `GetDouble`).
pub fn field_double(bytes: &[u8]) -> f64 {
    let mut value = 0.0;
    let mut sign = 1.0;
    let mut fraction = 0.0;
    for &byte in bytes {
        match byte {
            b' ' | b'+' if fraction > 0.0 => break,
            b' ' | b'+' => {}
            b'-' if fraction > 0.0 => break,
            b'-' => sign = -1.0,
            b'.' if fraction > 0.0 => break,
            b'.' => fraction = 10.0,
            b'0'..=b'9' if fraction > 0.0 => {
                value += f64::from(byte - b'0') / fraction;
                fraction *= 10.0;
            }
            b'0'..=b'9' => value = value * 10.0 + f64::from(byte - b'0'),
            _ => break,
        }
    }
    value * sign
}

/// `text`'s number with a point and an exponent (LookDBF's `a_dbl`).
pub fn double(text: &str) -> f64 {
    let text = text.trim();
    let end = text
        .char_indices()
        .find(|&(_, ch)| !(ch.is_ascii_digit() || matches!(ch, '+' | '-' | '.' | 'e' | 'E')))
        .map_or(text.len(), |(at, _)| at);
    let number = &text[..end];
    number.parse().unwrap_or_else(|_| {
        let mantissa: String = number
            .chars()
            .take_while(|ch| *ch != 'e' && *ch != 'E')
            .collect();
        mantissa.parse().unwrap_or(0.0)
    })
}

/// `value` as C's `%{width}.{precision}g`: the shorter of the fixed and the exponent forms, trailing
/// zeros of the fraction dropped, right-aligned to `width`.
pub fn general(value: f64, width: usize, precision: usize) -> String {
    let precision = precision.max(1);
    if !value.is_finite() {
        let text = if value.is_nan() {
            "nan".to_string()
        } else if value > 0.0 {
            "inf".to_string()
        } else {
            "-inf".to_string()
        };
        return format!("{text:>width$}");
    }
    let exponent_form = format!("{:.*e}", precision - 1, value);
    let (mantissa, exponent) = exponent_form
        .split_once('e')
        .unwrap_or((&exponent_form, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let text = if exponent < -4 || exponent >= precision as i32 {
        let mantissa = trim_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{mantissa}e{sign}{:02}", exponent.abs())
    } else {
        let decimals = (precision as i32 - 1 - exponent).max(0) as usize;
        trim_zeros(&format!("{value:.decimals$}")).to_string()
    };
    format!("{text:>width$}")
}

fn trim_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

#[cfg(test)]
#[path = "numbers_tests.rs"]
mod tests;
