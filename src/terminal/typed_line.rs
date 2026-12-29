//! What becomes of a typed line before anything is started (FAR's `CommandLine::ExecString`): `@` before
//! it keeps it off the user screen, the console's aliases (`doskey`) are put in, and the conditions
//! `if [not] exist <name>` and `if [not] defined <variable>` are answered by the program, so what follows
//! them may be a command of its own (`if exist x cd x`).

/// A line as typed, its `@` and alias done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    line: String,
    echo: bool,
}

/// What a typed line comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedLine {
    /// To run; none when a condition is not met or nothing is left.
    pub command: Option<String>,
    /// To show after the prompt; none for a line with `@`.
    pub shown: Option<String>,
}

impl TypedLine {
    /// `line` to run as it is.
    pub fn plain(line: &str) -> Self {
        Self {
            command: Some(line.to_string()),
            shown: Some(line.to_string()),
        }
    }
}

/// `line` without its `@`; `alias` gives the line a console's alias stands for.
pub fn prepare_line(line: &str, alias: &dyn Fn(&str) -> Option<String>) -> Prepared {
    let mut echo = true;
    let line = without_at(line, &mut echo);
    Prepared {
        line: alias(line).unwrap_or_else(|| line.to_string()),
        echo,
    }
}

impl Prepared {
    /// Whether it begins with a condition: a name to look for on a disk, maybe a slow one.
    pub fn has_condition(&self) -> bool {
        taken(blanks_skipped(self.line.trim_start_matches('@')), "if ").is_some()
    }

    pub fn decide(
        self,
        exists: &dyn Fn(&str) -> bool,
        defined: &dyn Fn(&str) -> bool,
    ) -> TypedLine {
        let mut echo = self.echo;
        let Some(rest) = after_conditions(&self.line, exists, defined) else {
            return TypedLine {
                command: None,
                shown: echo.then_some(self.line),
            };
        };
        let command = without_at(rest, &mut echo).to_string();
        TypedLine {
            shown: echo.then(|| command.clone()),
            command: (!command.is_empty()).then_some(command),
        }
    }
}

fn without_at<'a>(line: &'a str, echo: &mut bool) -> &'a str {
    if line.starts_with('@') {
        *echo = false;
    }
    line.trim_start_matches('@')
}

fn blanks_skipped(text: &str) -> &str {
    text.trim_start_matches([' ', '\t'])
}

/// `text` after `word` (any case), when it begins with it.
fn taken<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let head = text.get(..word.len())?;
    head.eq_ignore_ascii_case(word).then(|| &text[word.len()..])
}

/// What `line` runs once its conditions are met, one after another; none when one is not. A line with no
/// condition, or one that breaks off, is given back whole: the interpreter's to run or refuse.
fn after_conditions<'a>(
    line: &'a str,
    exists: &dyn Fn(&str) -> bool,
    defined: &dyn Fn(&str) -> bool,
) -> Option<&'a str> {
    let mut left = line;
    let mut rest = blanks_skipped(line.trim_start_matches('@'));
    while let Some(condition) = condition(rest) {
        let met = if condition.exist {
            exists(&condition.name)
        } else {
            defined(&condition.name)
        };
        if met == condition.not {
            return None;
        }
        rest = blanks_skipped(condition.rest);
        left = rest;
    }
    Some(left)
}

struct Condition<'a> {
    not: bool,
    exist: bool,
    name: String,
    /// From the blank after the name on.
    rest: &'a str,
}

fn condition(text: &str) -> Option<Condition<'_>> {
    let text = blanks_skipped(taken(text, "if ")?);
    let (not, text) = match taken(text, "not ") {
        Some(rest) => (true, blanks_skipped(rest)),
        None => (false, text),
    };
    let (exist, text) = match taken(text, "exist ") {
        Some(rest) => (true, blanks_skipped(rest)),
        None => (false, blanks_skipped(taken(text, "defined ")?)),
    };
    let mut quoted = false;
    let end = text.find(|ch| {
        quoted ^= ch == '"';
        ch == ' ' && !quoted
    })?;
    Some(Condition {
        not,
        exist,
        name: text[..end].replace('"', ""),
        rest: &text[end..],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str, exists: bool, defined: bool) -> TypedLine {
        prepare_line(line, &|_| None).decide(&|_| exists, &|_| defined)
    }

    fn runs(line: &str, exists: bool, defined: bool) -> Option<String> {
        read(line, exists, defined).command
    }

    #[test]
    fn an_at_sign_keeps_the_line_off_the_screen() {
        assert_eq!(read("dir", true, true), TypedLine::plain("dir"));
        let quiet = |command: Option<&str>| TypedLine {
            command: command.map(str::to_string),
            shown: None,
        };
        assert_eq!(read("@dir /b", true, true), quiet(Some("dir /b")));
        assert_eq!(read("@@dir", true, true), quiet(Some("dir")));
        assert_eq!(read("@", true, true), quiet(None));
        assert_eq!(
            read("if exist x @dir", true, true),
            quiet(Some("dir")),
            "after the condition too"
        );
    }

    #[test]
    fn a_line_after_its_conditions_runs_only_when_they_are_met() {
        for (line, exists, defined, command) in [
            ("if exist bar foo", true, false, Some("foo")),
            ("if exist bar foo", false, true, None),
            ("  IF  Exist  bar  foo x", true, false, Some("foo x")),
            ("if not exist bar foo", false, false, Some("foo")),
            ("if not exist bar foo", true, false, None),
            ("if defined bar foo", false, true, Some("foo")),
            ("if not defined bar foo", false, true, None),
            ("if exist a if defined b foo", true, true, Some("foo")),
            ("if exist a if defined b foo", true, false, None),
        ] {
            assert_eq!(
                runs(line, exists, defined).as_deref(),
                command,
                "{line}: {exists} {defined}"
            );
        }
    }

    #[test]
    fn a_condition_not_met_only_shows_the_line() {
        assert_eq!(
            read("if exist bar foo", false, false),
            TypedLine {
                command: None,
                shown: Some("if exist bar foo".to_string()),
            }
        );
    }

    #[test]
    fn what_is_no_whole_condition_is_the_interpreters() {
        for line in [
            "foo",
            " ",
            "if",
            "if exist",
            "if exist bar",
            "if errorlevel 1 foo",
            "iffy x",
            "if /i a==a foo",
        ] {
            assert_eq!(runs(line, false, false).as_deref(), Some(line), "{line}");
        }
        assert_eq!(
            runs("if exist a if exist b", true, true).as_deref(),
            Some("if exist b"),
            "what is left of it"
        );
    }

    #[test]
    fn a_name_in_quotes_is_looked_for_without_them() {
        let asked = std::cell::RefCell::new(Vec::new());
        let typed = prepare_line("if exist \"C:\\a b\\*\" foo", &|_| None).decide(
            &|name| {
                asked.borrow_mut().push(name.to_string());
                true
            },
            &|_| false,
        );
        assert_eq!(typed.command.as_deref(), Some("foo"));
        assert_eq!(asked.into_inner(), [r"C:\a b\*"]);
    }

    #[test]
    fn an_alias_is_put_in_before_the_conditions() {
        let alias = |line: &str| {
            line.strip_prefix("there ")
                .map(|rest| format!("if exist x {rest}"))
        };
        let prepared = prepare_line("there foo", &alias);
        assert!(prepared.has_condition());
        assert!(!prepare_line("foo", &alias).has_condition());
        let typed = prepared.decide(&|_| true, &|_| false);
        assert_eq!(typed.shown.as_deref(), Some("foo"));
    }
}
