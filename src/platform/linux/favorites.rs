//! far2l's `favorites` file (its `Mounts::Enum::AddFavorites`: the behaviour, not the code), here beside
//! the settings: each line, its ends' blanks cut, `#` a comment, expanded as far2l expands it (the
//! variables, unknown ones as nothing, and `$(command)`'s output, so a script can give several lines).
//! What a line says (the path and its columns, apart by tabs) is the location menu's to read
//! (`vfs::local::location_rules`: review of the Linux implementation E13).

use std::path::Path;

use super::variables::{self, Lookup};

/// The lines of the file `file` as far2l expands them; none when it cannot be read.
pub fn favorite_lines(file: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Vec::new();
    };
    let value = |name: &str| std::env::var(name).ok();
    let run = |line: &str| variables::shell_output(line);
    let lookup = Lookup {
        value: &value,
        empty_if_missing: true,
        run: Some(&run),
    };
    lines_of(&text, &lookup)
}

/// The file's lines expanded, the comments and the empty ones left out.
fn lines_of(text: &str, lookup: &Lookup) -> Vec<String> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let line = line.trim_matches([' ', '\t', '\r', '\n']);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let expanded = variables::expand(line, lookup);
        lines.extend(
            (expanded.split('\n'))
                .filter(|line| !line.is_empty())
                .map(str::to_string),
        );
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_expanded_as_far2l_does() {
        let value = |name: &str| (name == "HOME").then(|| "/home/me".to_string());
        let run = |line: &str| Some(format!("/srv/{line}\tscript\n/srv/b\n"));
        let lookup = Lookup {
            value: &value,
            empty_if_missing: true,
            run: Some(&run),
        };
        let text = "  # a comment\n\n~/work\tWork\n-\tServers\n$(a)\n$NONE/x\t\t\tlast\n";
        assert_eq!(
            lines_of(text, &lookup),
            [
                "/home/me/work\tWork",
                "-\tServers",
                "/srv/a\tscript",
                "/srv/b",
                "/x\t\t\tlast",
            ]
        );
    }

    #[test]
    fn a_file_that_is_not_there_gives_none() {
        let temp = tempfile::tempdir().unwrap();
        assert!(favorite_lines(&temp.path().join("favorites")).is_empty());
        let file = temp.path().join("mine");
        std::fs::write(&file, "/tmp\t$(echo from a script)\n").unwrap();
        assert_eq!(favorite_lines(&file), ["/tmp\tfrom a script"]);
    }
}
