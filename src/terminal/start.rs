//! Starting what does not use the program's console: in a window of its own (Shift+Enter), with the
//! administrator's rights (Ctrl+Alt+Enter).

use std::path::Path;

use super::Environment;
use crate::platform::files::AsText as _;
use crate::platform::process::{self, Ended, ExecuteFailure, ExecuteSource, Execution};

/// How a line or a file is started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StartMode {
    /// The line is a file of a panel: nothing in its name means anything.
    pub file: bool,
    /// In a console window of its own, not waited for.
    pub new_window: bool,
    /// With the administrator's rights.
    pub run_as: bool,
}

/// As FAR's prompt: a file by its name, a line as typed.
pub fn shown_line(line: &str, mode: StartMode) -> String {
    if mode.file {
        Path::new(line)
            .file_name()
            .map_or_else(|| line.to_string(), |name| name.text().into_owned())
    } else {
        line.to_string()
    }
}

/// Starts what `request` asks for, unless its folder is gone: the shell would start a document in another
/// folder then.
pub(super) fn execute(request: &Execution) -> Result<Ended, ExecuteFailure> {
    match std::fs::metadata(request.dir) {
        Ok(_) => process::execute(request),
        Err(error) => Err(ExecuteFailure::CannotExecute {
            interpreter: false,
            error,
        }),
    }
}

/// Starts `line` in `dir` beside the program, not waited for. Looks for the program on the disk: not
/// for the UI's thread.
pub fn start_beside(
    dir: &Path,
    line: &str,
    mode: StartMode,
    environment: &Environment,
) -> Result<(), ExecuteFailure> {
    let expanded = environment.expand(line);
    execute(&Execution {
        source: if mode.file {
            ExecuteSource::File(Path::new(line))
        } else {
            ExecuteSource::Line(&expanded)
        },
        dir,
        variables: environment.changes(),
        no_wait: true,
        run_as: mode.run_as,
        detach_key: None,
    })
    .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_shown_by_its_name_and_a_line_as_typed() {
        let file = StartMode {
            file: true,
            ..StartMode::default()
        };
        assert_eq!(shown_line("C:/dir/a b.exe", file), "a b.exe");
        assert_eq!(
            shown_line("C:/dir/a b.exe -x", StartMode::default()),
            "C:/dir/a b.exe -x"
        );
    }
}
