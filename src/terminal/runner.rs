//! The console session under test (Windows): the program's own console is the developer's here, not to
//! be drawn on, so each line of a test's user screen runs in the test binary started again in a pseudo
//! console, where the real `ConsoleSession` shows it, gives it the console and takes it back. What
//! could not be started comes back through the exit code. No part of the program.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use portable_pty::CommandBuilder;

use super::{Environment, Order, UserScreen, Work, pty};
use crate::platform::process::{self, ExecuteFailure};
use crate::platform::user_console;

/// The command line to run, the file's path or the lines to list (an environment variable: no quoting
/// rules to get wrong).
const LINE_VARIABLE: &str = "NOVA_COMMANDER_RUN_LINE";
/// The line to show; not there for one that is not shown.
const SHOWN_VARIABLE: &str = "NOVA_COMMANDER_RUN_SHOWN";
/// The prompt it is shown after; not there for the default one.
const PROMPT_VARIABLE: &str = "NOVA_COMMANDER_RUN_PROMPT";
/// Which [`Work`] it is.
const WORK_VARIABLE: &str = "NOVA_COMMANDER_RUN_WORK";
/// The folder to run the line in: portable-pty starts a process whose folder is gone in the home folder.
const DIR_VARIABLE: &str = "NOVA_COMMANDER_RUN_DIR";
/// The rows the program keeps under its command line.
const GAP_VARIABLE: &str = "NOVA_COMMANDER_RUN_GAP";

/// What the command must not see: forgotten as soon as they are read.
const OWN_VARIABLES: [&str; 6] = [
    LINE_VARIABLE,
    PROMPT_VARIABLE,
    SHOWN_VARIABLE,
    WORK_VARIABLE,
    DIR_VARIABLE,
    GAP_VARIABLE,
];

/// A runner's exit code that is a report and not the command's: the high half says what, the low half
/// the system's error.
const CANNOT_EXECUTE: u32 = 0xE0FA_0000;
const CANNOT_INVOKE_INTERPRETER: u32 = 0xE0FC_0000;
const REPORT_MASK: u32 = 0xFFFF_0000;

/// A [`Work`] as it is told to a runner: its name and its text.
fn told(work: &Work) -> (&'static str, String) {
    match work {
        Work::Line(line) => ("line", line.clone()),
        Work::File(path) => ("file", path.to_string_lossy().into_owned()),
        Work::Nothing => ("nothing", String::new()),
        Work::Clear => ("clear", String::new()),
        Work::List(lines) => ("list", lines.join("\n")),
    }
}

fn understood(name: &str, text: String) -> Work {
    match name {
        "line" => Work::Line(text),
        "file" => Work::File(text.into()),
        "clear" => Work::Clear,
        "list" => Work::List(text.lines().map(str::to_string).collect()),
        _ => Work::Nothing,
    }
}

/// The variables a runner is started with; `None` removes one. The runner's own come last: `set` cannot
/// change them.
fn variables(
    order: &Order,
    gap: u16,
    environment: &Environment,
) -> Vec<(OsString, Option<OsString>)> {
    let mut variables: Vec<(OsString, Option<OsString>)> = environment
        .changes()
        .iter()
        .map(|(name, value)| (name.into(), value.as_ref().map(OsString::from)))
        .collect();
    let (work, text) = told(&order.work);
    variables.extend([
        (LINE_VARIABLE.into(), Some(text.into())),
        (SHOWN_VARIABLE.into(), order.shown.as_ref().map(Into::into)),
        (
            PROMPT_VARIABLE.into(),
            order.prompt.as_ref().map(Into::into),
        ),
        (WORK_VARIABLE.into(), Some(work.into())),
        (DIR_VARIABLE.into(), Some(order.dir.as_os_str().into())),
        (GAP_VARIABLE.into(), Some(gap.to_string().into())),
    ]);
    variables
}

/// The process that carries `order` out with `environment`'s changes, `gap` rows kept under it.
pub(super) fn command(
    order: &Order,
    gap: u16,
    environment: &Environment,
) -> io::Result<CommandBuilder> {
    let mut command = pty::command(crate::platform::program::own_exe()?);
    // The test binary runs the one test that turns it into a runner.
    command.args([
        "terminal::runner::tests::runner_process",
        "--exact",
        "--nocapture",
        "--quiet",
        "--test-threads=1",
    ]);
    command.cwd(&order.dir);
    for (name, value) in variables(order, gap, environment) {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        }
    }
    Ok(command)
}

/// The runner's exit code for `failure`.
fn report(failure: &ExecuteFailure) -> u32 {
    let ExecuteFailure::CannotExecute { interpreter, error } = failure;
    let kind = if *interpreter {
        CANNOT_INVOKE_INTERPRETER
    } else {
        CANNOT_EXECUTE
    };
    let code = error.raw_os_error().unwrap_or(0).unsigned_abs();
    kind | (code & !REPORT_MASK)
}

/// What a runner's exit code reports; `None` for a line that ran.
pub(super) fn failure_of(code: u32) -> Option<ExecuteFailure> {
    let error = || io::Error::from_raw_os_error((code & !REPORT_MASK).cast_signed());
    match code & REPORT_MASK {
        CANNOT_EXECUTE => Some(ExecuteFailure::CannotExecute {
            interpreter: false,
            error: error(),
        }),
        CANNOT_INVOKE_INTERPRETER => Some(ExecuteFailure::CannotExecute {
            interpreter: true,
            error: error(),
        }),
        _ => None,
    }
}

/// Whether this process is a runner: the console it is in is there to be drawn on.
static RUNNER: AtomicBool = AtomicBool::new(false);

pub(super) fn is_runner() -> bool {
    RUNNER.load(Ordering::SeqCst)
}

/// The runner's whole life; returns the exit code for the process.
fn run() -> io::Result<u32> {
    let text = |name| std::env::var(name).unwrap_or_default();
    let order = Order {
        dir: PathBuf::from(text(DIR_VARIABLE)),
        prompt: std::env::var(PROMPT_VARIABLE).ok(),
        shown: std::env::var(SHOWN_VARIABLE).ok(),
        work: understood(&text(WORK_VARIABLE), text(LINE_VARIABLE)),
    };
    let gap = text(GAP_VARIABLE).parse().unwrap_or(0);
    process::forget_variables(&OWN_VARIABLES);
    process::survive_ctrl_break();
    RUNNER.store(true, Ordering::SeqCst);
    user_console::begin_console_output()?;
    let size = user_console::read_console_screen()?;
    let mut screen = UserScreen::new(size.rows, size.columns)?;
    screen.set_gap(gap);
    screen.give(order, &Environment::default())?;
    while screen.is_console_wanted() {
        screen.pump_waiting(Duration::from_secs(1))?;
    }
    // The next runner finds the console as this one did.
    user_console::give_console();
    Ok(screen
        .take_failure()
        .map_or(0, |(_, failure)| report(&failure)))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn a_failure_goes_through_the_exit_code_and_a_commands_own_code_does_not() {
        let cannot = ExecuteFailure::CannotExecute {
            interpreter: false,
            error: io::Error::from_raw_os_error(1155),
        };
        let Some(ExecuteFailure::CannotExecute { interpreter, error }) =
            failure_of(report(&cannot))
        else {
            panic!("reported");
        };
        assert!(!interpreter);
        assert_eq!(error.raw_os_error(), Some(1155));
        let invoke = ExecuteFailure::CannotExecute {
            interpreter: true,
            error: io::Error::from_raw_os_error(2),
        };
        assert!(matches!(
            failure_of(report(&invoke)),
            Some(ExecuteFailure::CannotExecute {
                interpreter: true,
                ..
            })
        ));
        for own in [0, 1, 255, 0xC000_013A, 0xE06D_7363] {
            assert!(failure_of(own).is_none(), "{own:#x}");
        }
    }

    #[test]
    fn the_runner_variables_cannot_be_changed_with_set() {
        let mut environment = Environment::default();
        environment.set(LINE_VARIABLE, "del *");
        environment.set(WORK_VARIABLE, "file");
        environment.set("NC_RUNNER_TEST", "kept");
        environment.set(SHOWN_VARIABLE, "something else");
        let dir = Path::new(r"C:\dir");
        let run = command(&Order::line(dir, "echo"), 1, &environment).unwrap();
        assert_eq!(run.get_env(LINE_VARIABLE), Some("echo".as_ref()));
        assert_eq!(run.get_env(SHOWN_VARIABLE), Some("echo".as_ref()));
        assert_eq!(run.get_env(WORK_VARIABLE), Some("line".as_ref()));
        assert_eq!(run.get_env("NC_RUNNER_TEST"), Some("kept".as_ref()));
        assert_eq!(run.get_env(DIR_VARIABLE), Some(dir.as_os_str()));
        let quiet = Order {
            shown: None,
            ..Order::line(dir, "echo")
        };
        let quiet = command(&quiet, 1, &environment).unwrap();
        assert_eq!(quiet.get_env(SHOWN_VARIABLE), None);
    }

    #[test]
    fn every_kind_of_work_reaches_the_runner_as_it_is() {
        for work in [
            Work::Line("a \"b\"".to_string()),
            Work::File(r"C:\a b\c.exe".into()),
            Work::Nothing,
            Work::Clear,
            Work::List(vec!["A=1".to_string(), "B=2".to_string()]),
        ] {
            let (name, text) = told(&work);
            assert_eq!(understood(name, text), work);
        }
    }

    /// The runner inside the test binary: started by [`command`], a no-op in a normal test run.
    #[test]
    fn runner_process() {
        if std::env::var_os(LINE_VARIABLE).is_some() {
            std::process::exit(run().map_or(1, u32::cast_signed));
        }
    }
}
