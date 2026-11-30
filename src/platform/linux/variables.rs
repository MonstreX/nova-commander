//! The shell's words in a text, as far2l expands them (its `Environment::ExpandString`: the behaviour,
//! not the code): `~` starting a word (alone or before `/`) the home folder, `$NAME` and `${NAME}` a
//! variable, `\$` a dollar kept; and, where far2l allows it (its `favorites` file), `$(command)` the
//! command's output, itself expanded first and its output after, both without commands.

use std::process::{Command, Stdio};

/// What a name or a command gives: a variable's value, a command's output.
pub(super) type Answer<'a> = &'a dyn Fn(&str) -> Option<String>;

/// What a text's words are looked up with.
pub(super) struct Lookup<'a> {
    /// A variable's value.
    pub value: Answer<'a>,
    /// far2l's `empty_if_missing`: an unknown variable (and a command that does not run) gives
    /// nothing; else it stays as written.
    pub empty_if_missing: bool,
    /// A command's output, where commands run; `None` leaves `$(...)` as written.
    pub run: Option<Answer<'a>>,
}

/// Replaces the variables in `text` (`~`, `$NAME`, `${NAME}`) with their values; unknown names stay as
/// written.
pub fn expand_variables(text: &str, value: &dyn Fn(&str) -> Option<String>) -> String {
    expand(
        text,
        &Lookup {
            value,
            empty_if_missing: false,
            run: None,
        },
    )
}

/// `text` with its words replaced as `lookup` says.
pub(super) fn expand(text: &str, lookup: &Lookup) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut word_start = true;
    let mut at = 0;
    while at < chars.len() {
        let ch = chars[at];
        let next = chars.get(at + 1).copied();
        if word_start && ch != ' ' {
            word_start = false;
            if ch == '~' && next.is_none_or(|next| next == '/') {
                out.push_str(&found(lookup, "HOME", "~"));
                at += 1;
                continue;
            }
        }
        if let Some((replaced, used)) = word_at(&chars[at..], lookup) {
            out.push_str(&replaced);
            at += used;
            continue;
        }
        word_start = ch == ' ';
        out.push(ch);
        at += 1;
    }
    out
}

/// The `$` word (or `\$`) at the start of `chars`: what it gives and how many characters it takes.
fn word_at(chars: &[char], lookup: &Lookup) -> Option<(String, usize)> {
    let text = |range: std::ops::Range<usize>| chars[range].iter().collect::<String>();
    match chars {
        ['\\', '$', ..] => Some(("$".to_string(), 2)),
        ['$', '(', _, ..] => {
            let end = chars.iter().position(|&ch| ch == ')')?;
            Some((command(&text(2..end), &text(0..end + 1), lookup), end + 1))
        }
        ['$', '{', _, ..] => {
            let end = chars.iter().position(|&ch| ch == '}')?;
            Some((found(lookup, &text(2..end), &text(0..end + 1)), end + 1))
        }
        ['$', first, ..] if first.is_ascii_alphabetic() => {
            let end = (chars.iter().skip(1))
                .position(|&ch| !ch.is_ascii_alphanumeric() && ch != '_')
                .map_or(chars.len(), |at| at + 1);
            Some((found(lookup, &text(1..end), &text(0..end)), end))
        }
        _ => None,
    }
}

/// A variable's value, else nothing or the word as written.
fn found(lookup: &Lookup, name: &str, written: &str) -> String {
    match (lookup.value)(name) {
        Some(value) => value,
        None if lookup.empty_if_missing => String::new(),
        None => written.to_string(),
    }
}

/// far2l's `RunCommand`: the command expanded, run, its output's ends' line breaks cut and the output
/// expanded, both without commands (far2l: "for security").
fn command(line: &str, written: &str, lookup: &Lookup) -> String {
    let Some(run) = lookup.run else {
        return written.to_string();
    };
    let plain = Lookup {
        run: None,
        ..*lookup
    };
    let output = run(&expand(line, &plain)).unwrap_or_default();
    expand(output.trim_matches(['\r', '\n']), &plain)
}

/// How long a favourite's `$(command)` may run: past it its process group is killed.
const COMMAND_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// A command's output through `/bin/sh -c` (far2l's `POpen`); none when it cannot start or does not end
/// within [`COMMAND_WAIT`]: then it is killed with what it started (its process group of its own;
/// review of the Linux implementation B13: one that never ended held the location menu's reading).
pub(super) fn shell_output(line: &str) -> Option<String> {
    shell_output_within(line, COMMAND_WAIT)
}

fn shell_output_within(line: &str, limit: std::time::Duration) -> Option<String> {
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    use std::time::Instant;
    let mut child = Command::new("/bin/sh")
        .args(["-c", line])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::Builder::new()
        .name("favourite's command".to_string())
        .spawn(move || {
            let mut bytes = Vec::new();
            let _ = out.read_to_end(&mut bytes);
            bytes
        })
        .ok()?;
    let started = Instant::now();
    let pause = std::time::Duration::from_millis(10);
    let ended = loop {
        match child.try_wait() {
            Ok(Some(_)) => break true,
            Ok(None) if started.elapsed() < limit => std::thread::sleep(pause),
            _ => break false,
        }
    };
    if !ended {
        if let Some(group) = i32::try_from(child.id())
            .ok()
            .and_then(rustix::process::Pid::from_raw)
        {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
        let _ = child.wait();
        return None;
    }
    // Something it started may still hold the output: it is not waited for long.
    let deadline = Instant::now() + pause * 50;
    while !reader.is_finished() && Instant::now() < deadline {
        std::thread::sleep(pause);
    }
    let bytes = reader.is_finished().then(|| reader.join().ok()).flatten()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(name: &str) -> Option<String> {
        match name {
            "HOME" => Some("/home/me".to_string()),
            "A_1" => Some("one".to_string()),
            _ => None,
        }
    }

    #[test]
    fn variables_and_home_are_far2ls() {
        let expanded = |text: &str| expand_variables(text, &value);
        assert_eq!(
            expanded("~/x ~ a~ ~y"),
            "/home/me/x ~ a~ ~y",
            "far2l's: alone at the end"
        );
        assert_eq!(expanded("a ~"), "a /home/me");
        assert_eq!(expanded("$A_1/${A_1}x $A_1.z"), "one/onex one.z");
        assert_eq!(
            expanded("$NONE ${NONE} \\$A_1 $ $1"),
            "$NONE ${NONE} $A_1 $ $1"
        );
        assert_eq!(
            expanded("$(echo hi) ${A_1"),
            "$(echo hi) ${A_1",
            "no command here"
        );
    }

    #[test]
    fn commands_run_where_allowed_and_unknowns_go() {
        let run = |line: &str| Some(format!("[{line}]\n$A_1 $(no)\n"));
        let lookup = Lookup {
            value: &value,
            empty_if_missing: true,
            run: Some(&run),
        };
        assert_eq!(expand("$(ls $A_1)/$NONE", &lookup), "[ls one]\none $(no)/");
    }

    #[test]
    fn the_shell_gives_a_commands_output() {
        assert_eq!(shell_output("echo a; echo b").as_deref(), Some("a\nb\n"));
    }

    /// Review B13: a command that does not end is killed with what it started, nothing waits on it.
    #[test]
    fn a_command_that_does_not_end_is_killed_with_its_own() {
        let marker = format!("nc-test-favourite-{}", std::process::id());
        let started = std::time::Instant::now();
        let line = format!("sleep 30 & exec -a {marker} sleep 31");
        let output = shell_output_within(&line, std::time::Duration::from_millis(300));
        assert_eq!(output, None);
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(200));
        let left = Command::new("pgrep").args(["-f", &marker]).output();
        assert!(
            left.is_ok_and(|left| left.stdout.is_empty()),
            "nothing left"
        );
    }
}
