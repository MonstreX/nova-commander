//! What the back shell is given (far2l's `vtshell_compose.cpp`, its behaviour): each command line goes
//! into a script the shell sources, between a start mark and an exit mark with the line's code; a line
//! that ends well leaves the folder it ended in, in a file, for the panel. The prompt is the exit mark
//! too, so a line stopped by Ctrl+C still ends.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::Path;

use crate::platform::files::path_text;

/// The shell's variable keeping the line's code.
const RESULT: &str = "NCRESULT";

/// A mark of its own for each wait: 16 hexadecimal digits no output is likely to hold.
pub fn new_mark() -> String {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos()),
    );
    format!("{:016x}", hasher.finish())
}

/// The shell's command printing `mark` (`tail` after it unquoted inside double quotes, `$NCRESULT`).
/// Its first character is apart, so the line echoed as typed never holds the mark whole (far2l's).
fn print_mark(mark: &str, tail: &str) -> String {
    let mut chars = mark.chars();
    let first = chars.next().unwrap_or('0');
    format!(
        "printf '\\033_nc_%s%s\\007' '{first}' \"{}{tail}\"",
        chars.as_str()
    )
}

/// What is typed until the shell answers that it started (again every while: an interactive shell may
/// drop what comes before its first prompt).
pub fn startup(mark: &str) -> String {
    format!(" {}\n", print_mark(mark, ""))
}

/// `text` in single quotes, its own quotes kept.
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// The script running `line` in `dir` between the marks; the folder it ends in goes to `pwd` when it
/// ends well and does not go into the background. The shell then leaves the folder for the home one,
/// holding none (far2l's `cd ~`).
pub fn script(dir: &Path, line: &str, start: &str, exit: &str, pwd: &Path) -> String {
    let mut script = format!(
        "PS1='\\033''_nc_''{exit}${RESULT}\\007'; PS2=''; PS3=''; PS4=''; PROMPT_COMMAND=''\n"
    );
    script.push_str(&print_mark(start, ""));
    script.push('\n');
    script.push_str(&format!("{RESULT}=1\n"));
    script.push_str(&format!("cd {} && {line}\n", quoted(&path_text(dir))));
    script.push_str(&format!("{RESULT}=$?\n"));
    if !line.trim_end().ends_with('&') {
        script.push_str(&format!(
            "if [ ${RESULT} -eq 0 ]; then pwd >{}; fi\n",
            quoted(&path_text(pwd))
        ));
    }
    script.push_str("cd ~\n");
    script
}

/// What is typed to run `script`: Ctrl+U empties what was typed meanwhile, the space keeps the line out
/// of the history (with `ignorespace`), the exit mark carries the code, the prompt is emptied.
pub fn typed(script: &Path, exit: &str) -> String {
    format!(
        "\u{15} . {};{};PS1=''\n",
        quoted(&path_text(script)),
        print_mark(exit, &format!("${RESULT}"))
    )
}

/// The code of an exit mark (`exit` then the code), `None` for another mark.
pub fn exit_code(mark: &str, exit: &str) -> Option<i32> {
    let code = mark.strip_prefix(exit)?;
    Some(code.trim().parse().unwrap_or(-1))
}

/// `HISTCONTROL` keeping lines that start with a space out of the history (far2l's
/// `VTSanitizeHistcontrol`), the user's other choices kept.
pub fn histcontrol(current: Option<&str>) -> String {
    match current.map(str::trim) {
        None | Some("") => "ignorespace".to_string(),
        Some(value)
            if value
                .split(':')
                .any(|part| part == "ignorespace" || part == "ignoreboth") =>
        {
            value.to_string()
        }
        Some(value) => format!("{value}:ignorespace"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_differ_and_are_hexadecimal() {
        let (one, two) = (new_mark(), new_mark());
        assert_ne!(one, two);
        assert_eq!(one.len(), 16);
        assert!(one.chars().all(|ch| ch.is_ascii_hexdigit()));
    }

    #[test]
    fn a_mark_is_printed_in_two_parts() {
        assert_eq!(
            print_mark("abc:", "$NCRESULT"),
            "printf '\\033_nc_%s%s\\007' 'a' \"bc:$NCRESULT\""
        );
        assert_eq!(startup("ab"), " printf '\\033_nc_%s%s\\007' 'a' \"b\"\n");
    }

    #[test]
    fn the_script_runs_the_line_in_its_folder_between_the_marks() {
        let script = script(
            Path::new("/tmp/it's"),
            "ls -l",
            "s1",
            "e1:",
            Path::new("/tmp/x.pwd"),
        );
        let lines: Vec<&str> = script.lines().collect();
        assert_eq!(
            lines,
            [
                "PS1='\\033''_nc_''e1:$NCRESULT\\007'; PS2=''; PS3=''; PS4=''; PROMPT_COMMAND=''",
                "printf '\\033_nc_%s%s\\007' 's' \"1\"",
                "NCRESULT=1",
                "cd '/tmp/it'\\''s' && ls -l",
                "NCRESULT=$?",
                "if [ $NCRESULT -eq 0 ]; then pwd >'/tmp/x.pwd'; fi",
                "cd ~",
            ]
        );
    }

    #[test]
    fn a_line_into_the_background_leaves_no_folder() {
        let script = script(Path::new("/"), "sleep 9 &", "s", "e:", Path::new("/p"));
        assert!(!script.contains("pwd"));
    }

    #[test]
    fn the_typed_line_sources_the_script_out_of_the_history() {
        assert_eq!(
            typed(Path::new("/tmp/c.sh"), "e1:"),
            "\u{15} . '/tmp/c.sh';printf '\\033_nc_%s%s\\007' 'e' \"1:$NCRESULT\";PS1=''\n"
        );
    }

    #[test]
    fn the_code_comes_with_the_exit_mark() {
        assert_eq!(exit_code("e1:0", "e1:"), Some(0));
        assert_eq!(exit_code("e1:130", "e1:"), Some(130));
        assert_eq!(exit_code("e1:", "e1:"), Some(-1));
        assert_eq!(exit_code("s1", "e1:"), None);
    }

    #[test]
    fn history_control_keeps_the_users_choice() {
        assert_eq!(histcontrol(None), "ignorespace");
        assert_eq!(histcontrol(Some("ignoreboth")), "ignoreboth");
        assert_eq!(histcontrol(Some("erasedups")), "erasedups:ignorespace");
        assert_eq!(
            histcontrol(Some("ignorespace:erasedups")),
            "ignorespace:erasedups"
        );
    }
}
