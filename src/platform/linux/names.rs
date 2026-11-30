//! The order of names on Linux: far2l's panel order (`ListNumStrCmp` with its `NumStrCmp`: the
//! behaviour, not the code) with its "Numeric sort" on, as the program sorts on Windows too: case
//! aside and digits compared as numbers ("file2" before "file10", leading zeros aside), then, for names
//! equal so, case (far2l's tie break), then the text.

use std::cmp::Ordering;

/// Names in the panels' order.
pub fn compare_names(a: &str, b: &str) -> Ordering {
    numeric(a, b, true)
        .then_with(|| numeric(a, b, false))
        .then_with(|| a.cmp(b))
}

/// [`compare_names`] of names in UTF-16.
pub fn compare_wide_names(a: &[u16], b: &[u16]) -> Ordering {
    compare_names(&String::from_utf16_lossy(a), &String::from_utf16_lossy(b))
}

/// far2l's `NumStrCmp`: character by character, a run of digits against a run of digits as a number.
fn numeric(a: &str, b: &str, ignore_case: bool) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let order = number(&mut a).cmp(&number(&mut b));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = if ignore_case {
                    lower(x).cmp(&lower(y))
                } else {
                    x.cmp(&y)
                };
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// A run of digits, its leading zeros aside, as its digits: a longer run is the larger number.
fn number(chars: &mut std::iter::Peekable<std::str::Chars>) -> (usize, String) {
    let mut digits = String::new();
    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
        if !(digits.is_empty() && digit == '0') {
            digits.push(digit);
        }
    }
    (digits.len(), digits)
}

fn lower(ch: char) -> char {
    ch.to_lowercase().next().unwrap_or(ch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Ordering::{Greater, Less};

    #[test]
    fn names_compare_as_far2ls_numeric_sort() {
        assert_eq!(compare_names("file2", "file10"), Less);
        assert_eq!(compare_names("file010", "file9"), Greater, "zeros aside");
        assert_eq!(compare_names("alpha", "Beta"), Less, "case aside");
        assert_eq!(compare_names("ель", "Яблоко"), Less, "any letters' case");
        assert_eq!(
            compare_names("ёлка", "яблоко"),
            Greater,
            "by the characters: far2l's"
        );
        assert_eq!(compare_names("my-project", "myapp"), Less);
        assert_eq!(compare_names("Readme", "readme"), Less, "then case");
        assert_eq!(compare_names("a1b", "a01b"), Greater, "then the text");
        let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(compare_wide_names(&wide("x9"), &wide("x10")), Less);
    }
}
