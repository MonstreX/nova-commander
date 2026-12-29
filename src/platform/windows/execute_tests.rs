//! What FAR's `Execute` makes of a line or a file: only what would be started, nothing is.

use super::*;

fn plain<'a>(source: ExecuteSource<'a>, dir: &'a Path) -> Execution<'a> {
    Execution {
        source,
        dir,
        variables: &[],
        no_wait: false,
        run_as: false,
        detach_key: None,
    }
}

fn request(source: ExecuteSource<'_>, dir: &Path) -> Target {
    target(&plain(source, dir)).unwrap()
}

#[test]
fn a_program_is_found_and_its_parameters_are_kept_as_typed() {
    let temp = tempfile::tempdir().unwrap();
    let found = request(ExecuteSource::Line("notepad \"a b\"  c"), temp.path());
    assert!(found.command.to_lowercase().ends_with("notepad.exe"));
    assert_eq!(found.parameters, "\"a b\"  c");
    assert!(!found.interpreter);
    assert_eq!(found.known, Known::Nothing);
    assert!(is_gui_program(Path::new(&found.command)));
}

#[test]
fn a_program_that_is_not_found_is_left_as_written() {
    let temp = tempfile::tempdir().unwrap();
    let found = request(ExecuteSource::Line("no-such-4e1 x"), temp.path());
    assert_eq!(found.command, "no-such-4e1");
    assert!(!found.interpreter);
    assert_eq!(
        found.known,
        Known::NotFound,
        "for the shell only: the system would look in this process's own folder"
    );
}

#[test]
fn complex_lines_and_the_interpreters_own_commands_go_to_it() {
    let temp = tempfile::tempdir().unwrap();
    for line in ["dir /b", "notepad x | more", "a && b"] {
        let found = request(ExecuteSource::Line(line), temp.path());
        assert!(found.interpreter, "{line}");
        assert_eq!(found.parameters, format!("/S /C \"{line}\""));
    }
}

#[test]
fn a_line_of_spaces_starts_nothing() {
    let temp = tempfile::tempdir().unwrap();
    assert_eq!(
        target(&plain(ExecuteSource::Line("   "), temp.path())),
        None
    );
}

#[test]
fn a_files_name_is_taken_literally_and_its_kind_comes_from_its_extension() {
    let dir = Path::new(r"C:\dir");
    let path = dir.join("a%PATH%b.exe");
    let program = request(ExecuteSource::File(&path), dir);
    assert_eq!(program.command, r"C:\dir\a%PATH%b.exe");
    assert_eq!(program.known, Known::Program);
    let path = dir.join("notes.txt");
    let document = request(ExecuteSource::File(&path), dir);
    assert_eq!(document.known, Known::Document);
    assert_eq!(known_class(&document).as_deref(), Some(".txt"));
}

#[test]
fn the_shell_is_told_the_class_of_a_known_file_but_for_a_link() {
    let of = |command: &str, known| {
        known_class(&Target {
            command: command.to_string(),
            parameters: String::new(),
            interpreter: false,
            known,
        })
    };
    assert_eq!(of(r"C:\a\b", Known::Document).as_deref(), Some("."));
    assert_eq!(of(r"C:\a\b.LNK", Known::Document), None);
    assert_eq!(of(r"C:\a\b.exe", Known::Program).as_deref(), Some(".exe"));
    assert_eq!(of("b.txt", Known::Nothing), None);
}

#[test]
fn the_interpreter_is_known_by_any_of_its_names_and_by_its_batch_files() {
    let named = |command: &str, interpreter| Target {
        command: command.to_string(),
        parameters: String::new(),
        interpreter,
        known: Known::Nothing,
    };
    for through_the_interpreter in [
        r"C:\a\run.BAT",
        r"C:\a\run.cmd",
        r"C:\a\run.bat ",
        r"C:\a\run.bat.",
        r"C:\a\.bat",
        r"C:\Windows\System32\CMD.EXE",
        "cmd",
    ] {
        assert!(
            runs_in_interpreter(&named(through_the_interpreter, false)),
            "{through_the_interpreter}"
        );
    }
    assert!(runs_in_interpreter(&named("anything", true)));
    assert!(!runs_in_interpreter(&named(r"C:\a\tool.exe", false)));
}

#[test]
fn a_folder_goes_to_the_system_with_a_separator_after_it() {
    let told = |dir: &str| String::from_utf16_lossy(&folder_for_call(Path::new(dir)));
    assert_eq!(told(r"C:\a "), "C:\\a \\\0");
    assert_eq!(told(r"C:\"), "C:\\\0");
}

#[test]
fn only_a_name_too_long_is_shortened() {
    assert_eq!(short_name(Path::new(r"C:\Windows"), LONGEST_FOLDER), None);
    assert_eq!(without_exact_prefix(r"\\?\C:\a"), r"C:\a");
    assert_eq!(without_exact_prefix(r"\\?\UNC\s\x"), r"\\s\x");
    assert_eq!(without_exact_prefix(r"C:\a"), r"C:\a");
}

/// The names go through one after the other, each once: a start that goes on failing ends.
#[test]
fn a_start_that_fails_for_another_reason_is_not_tried_again() {
    let target = Target {
        command: "x".to_string(),
        parameters: String::new(),
        interpreter: false,
        known: Known::Nothing,
    };
    let tried = std::cell::Cell::new(0);
    for code in [ERROR_FILE_NOT_FOUND, ERROR_DIRECTORY] {
        tried.set(0);
        let result = with_short_names(&target, Path::new(r"C:\"), |_, _| {
            tried.set(tried.get() + 1);
            Err(io::Error::from_raw_os_error(code))
        });
        assert_eq!(result.unwrap_err().raw_os_error(), Some(code));
        assert_eq!(tried.get(), 1, "a short name has nothing shorter");
    }
}

#[test]
fn with_the_administrators_rights_the_interpreter_goes_to_the_folder_first() {
    let dir = Path::new(r"C:\dir");
    let elevated = Execution {
        run_as: true,
        ..plain(ExecuteSource::Line("del *"), dir)
    };
    let line = target(&elevated).unwrap();
    assert!(line.interpreter);
    assert_eq!(line.parameters, r#"/S /C "cd /d "C:\dir" && del *""#);

    let batch = Target {
        command: r"C:\dir\run.bat".to_string(),
        parameters: "-x".to_string(),
        interpreter: false,
        known: Known::Program,
    };
    let batch = administrator_target(batch, &elevated);
    assert!(batch.interpreter);
    assert_eq!(
        batch.parameters,
        r#"/S /C "cd /d "C:\dir" && "C:\dir\run.bat" -x""#
    );

    let program = Target {
        command: r"C:\dir\tool.exe".to_string(),
        parameters: String::new(),
        interpreter: false,
        known: Known::Program,
    };
    assert!(!administrator_target(program, &elevated).interpreter);
}

#[test]
fn a_refused_prompt_is_no_failure_and_a_failure_keeps_a_system_error() {
    assert_eq!(
        failed(io::Error::from_raw_os_error(ERROR_CANCELLED), false).unwrap(),
        Ended::Code(0)
    );
    let failure = failed(io::Error::from_raw_os_error(5), true).unwrap_err();
    let ExecuteFailure::CannotExecute { interpreter, error } = failure;
    assert!(interpreter);
    assert_eq!(error.raw_os_error(), Some(5));
}
