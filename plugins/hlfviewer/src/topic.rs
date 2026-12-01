//! The help file in the editor as HlfViewer reads it (FAR's `IsHlf` and `FindTopic`): a topic's line
//! starts with `@` and a name, a line read by its number.

/// The name of the topic a line starts (FAR's `FindTopic`): `@` and a name that is not `-` or `+`
/// (a block's marks), no `=` on the line (an alias); trailing blanks not part of it.
#[must_use]
pub fn topic_of(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('@')?;
    if rest.starts_with(['-', '+']) || line.contains('=') {
        return None;
    }
    Some(rest.trim_end()).filter(|name| !name.is_empty())
}

/// The topic around line `from` of `lines` (FAR's `FindTopic`): the first topic's line from it up
/// (`forward`: down).
pub fn find_topic(
    read: &mut dyn FnMut(usize) -> Option<String>,
    from: usize,
    lines: usize,
    forward: bool,
) -> Option<String> {
    let found = |at: usize, read: &mut dyn FnMut(usize) -> Option<String>| {
        read(at).and_then(|line| topic_of(&line).map(str::to_string))
    };
    match forward {
        true => (from..lines).find_map(|at| found(at, read)),
        false => (0..=from.min(lines.saturating_sub(1)))
            .rev()
            .find_map(|at| found(at, read)),
    }
}

/// Whether the text of `lines` looks like a help file (FAR's `IsHlf`): of three lines at least, one
/// of the first three starts with `.Language=` (any case) and a topic follows from there.
pub fn looks_like_help(read: &mut dyn FnMut(usize) -> Option<String>, lines: usize) -> bool {
    if lines < 3 {
        return false;
    }
    let header = (0..3).find(|at| {
        read(*at).is_some_and(|line| {
            line.get(..10)
                .is_some_and(|start| start.eq_ignore_ascii_case(".Language="))
        })
    });
    header.is_some_and(|at| find_topic(read, at, lines, true).is_some())
}

#[cfg(test)]
#[path = "topic_tests.rs"]
mod tests;
