//! What the user screen is asked for: a line, a file, or only what the program itself puts there.

use std::path::{Path, PathBuf};

use super::TypedLine;

/// One entry of the user screen: the prompt with what is shown after it, then the work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub dir: PathBuf,
    /// The prompt as the command line shows it; none: the folder and the default mark.
    pub prompt: Option<String>,
    /// After the prompt; none: no prompt line at all (a line typed with `@`).
    pub shown: Option<String>,
    pub work: Work,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Work {
    /// A command line, run.
    Line(String),
    /// A file, run as it is: nothing in its name means anything.
    File(PathBuf),
    /// Nothing more: the program carried the line out itself.
    Nothing,
    /// The screen emptied (`cls`).
    Clear,
    /// These lines shown, a screen at a time (`set`).
    List(Vec<String>),
}

impl Order {
    /// `line` shown and run.
    pub fn line(dir: &Path, line: &str) -> Self {
        Self::typed(dir, TypedLine::plain(line))
    }

    /// The file `path` run, its name shown.
    pub fn file(dir: &Path, path: &Path) -> Self {
        let mode = super::StartMode {
            file: true,
            ..Default::default()
        };
        Self {
            dir: dir.to_path_buf(),
            prompt: None,
            shown: Some(super::shown_line(&path.to_string_lossy(), mode)),
            work: Work::File(path.to_path_buf()),
        }
    }

    /// Only `line` shown.
    pub fn shown(dir: &Path, line: &str) -> Self {
        Self {
            dir: dir.to_path_buf(),
            prompt: None,
            shown: Some(line.to_string()),
            work: Work::Nothing,
        }
    }

    /// A typed line as it was read.
    pub fn typed(dir: &Path, line: TypedLine) -> Self {
        Self {
            dir: dir.to_path_buf(),
            prompt: None,
            shown: line.shown,
            work: line.command.map_or(Work::Nothing, Work::Line),
        }
    }

    /// The command it runs, by its line or its file's path; none when it runs nothing.
    pub fn command(&self) -> Option<String> {
        match &self.work {
            Work::Line(line) => Some(line.clone()),
            Work::File(path) => Some(path.to_string_lossy().into_owned()),
            Work::Nothing | Work::Clear | Work::List(_) => None,
        }
    }

    /// The prompt the line is shown after.
    pub fn prompt_text(&self) -> String {
        self.prompt.clone().unwrap_or_else(|| {
            let folder = crate::platform::files::path_text(&self.dir);
            let folder = crate::platform::process::prompt_path(&folder);
            format!("{folder}{}", crate::platform::process::prompt_mark())
        })
    }

    /// FAR's `AddNewLine`: an empty row is kept under all but an empty line.
    pub fn adds_row(&self) -> bool {
        self.shown.as_deref().is_none_or(|line| !line.is_empty()) || self.work != Work::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_empty_line_keeps_no_row_under_it() {
        let dir = Path::new("dir");
        assert!(!Order::shown(dir, "").adds_row());
        assert!(Order::shown(dir, "cd x").adds_row());
        assert!(Order::line(dir, "dir").adds_row());
        let quiet = TypedLine {
            command: None,
            shown: None,
        };
        assert!(Order::typed(dir, quiet).adds_row());
    }

    #[test]
    fn a_command_is_what_runs_and_a_file_is_shown_by_its_name() {
        let dir = Path::new("dir");
        assert_eq!(
            Order::line(dir, "dir /b").command().as_deref(),
            Some("dir /b")
        );
        assert_eq!(Order::shown(dir, "cd x").command(), None);
        let file = Order::file(dir, &dir.join("a b.exe"));
        assert_eq!(file.shown.as_deref(), Some("a b.exe"));
        assert!(file.command().is_some_and(|path| path.ends_with("a b.exe")));
    }
}
