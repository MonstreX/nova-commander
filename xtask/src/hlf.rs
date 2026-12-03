//! The help files (ADR-0034): the repository's `assets/help/*.hlf` (and a plugin's `help/*.hlf`)
//! laid out beside the program with the `Index` topic's `<%INDEX%>` filled as FAR's `mkhlf.awk`
//! fills it: the contents' link, then every topic with a `$ #Title#` line by its title, a blank
//! line before each first letter.

use std::path::Path;

/// The repository's folder of the program's help files.
pub const HELP_DIR: [&str; 2] = ["assets", "help"];
/// A plugin's folder of its help files, beside its `src`.
pub const PLUGIN_HELP_DIR: &str = "help";
/// The mark the index takes the place of.
const INDEX_MARK: &str = "<%INDEX%>";
/// The mark the program's version takes the place of (FAR's `M4_MACRO_GET(FULLVERSION)` in its
/// help's contents).
const VERSION_MARK: &str = "<%VERSION%>";

/// The `.hlf` files of `from` laid out in `to`, their index filled and `version` put in its marks.
pub fn lay_out(from: &Path, to: &Path, version: &str) -> Result<(), String> {
    let Ok(files) = std::fs::read_dir(from) else {
        return Ok(());
    };
    for file in files.flatten() {
        let path = file.path();
        if path.extension().is_some_and(|ext| ext == "hlf") {
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let target = to.join(file.file_name());
            std::fs::write(&target, fill_version(&fill_index(&text), version))
                .map_err(|error| format!("{}: {error}", target.display()))?;
            super::laid(&target);
        }
    }
    Ok(())
}

/// `text` with each `<%VERSION%>` the program's `version`.
pub fn fill_version(text: &str, version: &str) -> String {
    text.replace(VERSION_MARK, version)
}

/// The title of a topic's `$ #Title#` line (`mkhlf.awk`'s `^\$[ ^]#(.+)#`, what follows the last
/// `#` kept).
fn title(line: &str) -> Option<String> {
    let rest = line
        .strip_prefix("$ #")
        .or_else(|| line.strip_prefix("$^#"))?;
    let end = rest.rfind('#').filter(|&end| end > 0)?;
    Some(format!("{}{}", &rest[..end], &rest[end + 1..]))
}

/// `text` with its `<%INDEX%>` line the index (FAR's `mkhlf.awk`).
pub fn fill_index(text: &str) -> String {
    if !text.lines().any(|line| line == INDEX_MARK) {
        return text.to_string();
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut contents = String::new();
    let mut entries: Vec<String> = Vec::new();
    let mut topic: Option<&str> = None;
    for (at, line) in lines.iter().enumerate() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields == ["@Contents"] {
            contents = (lines.get(at + 1).and_then(|next| title(next))).unwrap_or_default();
            topic = None;
            continue;
        }
        if fields.len() == 1
            && line.starts_with('@')
            && !line.starts_with("@ ")
            && fields[0] != "@Index"
            && !fields[0].contains('=')
        {
            topic = Some(fields[0]);
            continue;
        }
        if fields.len() > 1
            && let Some(name) = topic.take()
        {
            let warning = ["#Warning:", "#Error:", "#Предупреждение:", "#Ошибка:"];
            if fields[0] == "$"
                && !warning.contains(&fields[1])
                && let Some(title) = title(line)
            {
                entries.push(format!("{title}~{name}@"));
            }
        }
    }
    entries.sort();
    let mut index = vec![format!(" ~{contents}~@Contents@")];
    let mut first = None;
    for entry in entries {
        let letter = entry.chars().next();
        if letter != first {
            first = letter;
            index.push(String::new());
        }
        index.push(format!(" ~{entry}"));
    }
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        if line == INDEX_MARK {
            out.extend(index.iter().cloned());
        } else {
            out.push(line.to_string());
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// A file's topics, aliases among them (`@Name`, `@Alias=Topic`: `Alias`); the test's.
#[cfg(test)]
pub fn topics(text: &str) -> Vec<String> {
    (text.lines())
        .filter_map(|line| line.strip_prefix('@'))
        .map(str::trim_end)
        .filter(|name| !name.is_empty() && !name.starts_with(['+', '-', '=', '@', ' ']))
        .map(|name| name.split('=').next().unwrap_or(name).to_string())
        .collect()
}

/// The topics a file's links name in it (`~text~@Topic@`, `@@` in a topic `@`): another file's
/// (`<path\>Topic`), the program's own (`:Topic`) and a URL (one with `:`) left out; the test's.
#[cfg(test)]
pub fn links(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in text.lines().filter(|line| !line.starts_with('@')) {
        let chars: Vec<char> = line.chars().collect();
        let (mut at, mut in_link) = (0, false);
        while at < chars.len() {
            let ch = chars[at];
            if chars.get(at + 1) == Some(&ch) && matches!(ch, '~' | '#' | '@') {
                at += 2;
                continue;
            }
            if ch == '~' {
                if in_link && chars.get(at + 1) == Some(&'@') {
                    let mut name = String::new();
                    at += 2;
                    while at < chars.len() {
                        if chars[at] == '@' {
                            if chars.get(at + 1) == Some(&'@') {
                                name.push('@');
                                at += 2;
                                continue;
                            }
                            break;
                        }
                        name.push(chars[at]);
                        at += 1;
                    }
                    if !name.starts_with('<') && !name.contains(':') {
                        found.push(name);
                    }
                }
                in_link = !in_link;
            }
            at += 1;
        }
    }
    found
}

#[cfg(test)]
#[path = "hlf_tests.rs"]
mod tests;
