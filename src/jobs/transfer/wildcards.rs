//! A target name with `*` or `?` (FAR's `ConvertWildcards`): F5 / F6 to `*.bak` copies `a.txt` to
//! `a.txt.bak`, Shift+F6 to `*.old` renames `Курсы` to `Курсы.old`; each source makes its own name.
//! On Windows FAR's rules (`processname.cpp`, the rules of Windows' `ren`), on Unix far2l's older ones
//! (`mix/processname.cpp`): the two differ where a name has dots.

use crate::platform::files::OLDER_NAME_MASKS;

/// Whether a target name is a mask: it holds `*` or `?`.
pub fn is_mask(name: &str) -> bool {
    name.contains(['*', '?'])
}

/// The name `source` (a name, no folder) takes by `mask` (a name with `*` or `?`); empty when the
/// mask leaves nothing.
pub fn name_by_mask(source: &str, mask: &str) -> String {
    if OLDER_NAME_MASKS {
        older_rules(source, mask)
    } else {
        far_rules(source, mask)
    }
}

/// FAR's rules: `?` takes a character of the name but a dot; `*` followed by a character takes the
/// name up to that character's last place, `*` at the end the rest; `.` goes past the name's next dot;
/// any other character replaces one of the name's but a dot. A final dot is dropped.
pub(super) fn far_rules(source: &str, mask: &str) -> String {
    let mut name: &[char] = &source.chars().collect::<Vec<_>>();
    let wild: Vec<char> = mask.chars().collect();
    let mut made = String::new();
    let mut at = 0;
    while let Some(&wanted) = wild.get(at) {
        at += 1;
        match wanted {
            '?' => {
                if let Some((&first, rest)) = name.split_first()
                    && first != '.'
                {
                    made.push(first);
                    name = rest;
                }
            }
            '*' => {
                let Some(&next) = wild.get(at) else {
                    made.extend(name);
                    name = &[];
                    continue;
                };
                at += 1;
                let end = match next {
                    '?' => name.len(),
                    _ => name.iter().rposition(|&c| c == next).unwrap_or(name.len()),
                };
                made.extend(&name[..end]);
                if next != '?' {
                    made.push(next);
                }
                name = name.get(end + 1..).unwrap_or(&[]);
            }
            '.' => {
                made.push('.');
                let past = name
                    .iter()
                    .position(|&c| c == '.')
                    .map_or(name.len(), |dot| dot + 1);
                name = &name[past..];
            }
            other => {
                made.push(other);
                if let Some((&first, rest)) = name.split_first()
                    && first != '.'
                {
                    name = rest;
                }
            }
        }
    }
    if made.ends_with('.') {
        made.pop();
    }
    made
}

/// far2l's rules: `?` takes any character of the name, a dot too; `*` takes the name up to the next
/// character of the mask, up to the name's last dot when that is a `.` and the mask has no dot after
/// it; `.` goes past the name's next dot only when a `*` or `?` follows in the mask; any other
/// character replaces one of the name's but a dot. A final dot is dropped.
pub(super) fn older_rules(source: &str, mask: &str) -> String {
    let name: Vec<char> = source.chars().collect();
    let wild: Vec<char> = mask.chars().collect();
    let last_dot = name.iter().rposition(|&c| c == '.');
    let (mut from, mut at) = (0, 0);
    let mut made = String::new();
    while let Some(&wanted) = wild.get(at) {
        at += 1;
        match wanted {
            '?' => {
                if let Some(&c) = name.get(from) {
                    made.push(c);
                    from += 1;
                }
            }
            '*' => {
                let next = wild.get(at).copied();
                let up_to_last_dot =
                    next == Some('.') && last_dot.is_some() && !wild[at + 1..].contains(&'.');
                while let Some(&c) = name.get(from) {
                    let stop = if up_to_last_dot {
                        Some(from) == last_dot
                    } else {
                        Some(c) == next
                    };
                    if stop {
                        break;
                    }
                    made.push(c);
                    from += 1;
                }
            }
            '.' => {
                made.push('.');
                if wild[at..].iter().any(|&c| c == '*' || c == '?') {
                    while let Some(&c) = name.get(from) {
                        from += 1;
                        if c == '.' {
                            break;
                        }
                    }
                }
            }
            other => {
                made.push(other);
                if name.get(from).is_some_and(|&c| c != '.') {
                    from += 1;
                }
            }
        }
    }
    if made.ends_with('.') {
        made.pop();
    }
    made
}

#[cfg(test)]
#[path = "wildcards_tests.rs"]
mod tests;
