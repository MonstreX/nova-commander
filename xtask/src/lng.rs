//! The language files (ADR-0033): the program's English file made from its code, each
//! `msg!(Key, "English")` a `Key="English"` line in FAR's format (`.Language=English,English`, FAR's
//! escapes), and the other languages' files checked against the code's keys.

use std::collections::BTreeMap;
use std::path::Path;

/// The English file's name beside the program.
pub const ENGLISH_FILE: &str = "NovaEng.lng";
/// The repository's folder of the other languages' files, laid out beside the program.
pub const LANGUAGES_DIR: [&str; 2] = ["assets", "lang"];

/// The keys of the `.rs` files under `folder` and their English, by key; a key given two different
/// texts is an error (a key names one text).
pub fn code_texts(folder: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut texts = BTreeMap::new();
    let mut found = Vec::new();
    rust_files(folder, &mut found)?;
    found.sort();
    for file in found {
        let source = std::fs::read_to_string(&file)
            .map_err(|error| format!("{}: {error}", file.display()))?;
        let found = texts_of(&source).map_err(|error| format!("{}: {error}", file.display()))?;
        for (key, english) in found {
            match texts.get(&key) {
                Some(known) if *known != english => {
                    return Err(format!(
                        "{}: the key {key} is {english:?} here and {known:?} elsewhere",
                        file.display()
                    ));
                }
                _ => {
                    texts.insert(key, english);
                }
            }
        }
    }
    Ok(texts)
}

fn rust_files(folder: &Path, found: &mut Vec<std::path::PathBuf>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, found)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
    Ok(())
}

/// The `msg!(Key, "English")` of a source; those on a comment's line left out (the docs show the
/// macro). One not written so (a raw string, a key of another form) is an error: its text would be
/// missed.
pub fn texts_of(source: &str) -> Result<Vec<(String, String)>, String> {
    const MACRO: &str = "msg!(";
    let mut texts = Vec::new();
    let mut from = 0;
    while let Some(found) = source[from..].find(MACRO) {
        let at = from + found;
        from = at + MACRO.len();
        let line_start = source[..at].rfind('\n').map_or(0, |end| end + 1);
        if in_comment(&source[line_start..at]) {
            continue;
        }
        let text = one_text(&source[from..]).ok_or_else(|| {
            let line = source[line_start..].lines().next().unwrap_or_default();
            format!(
                "a msg! not read as `msg!(Key, \"English\")`: {}",
                line.trim()
            )
        })?;
        texts.push(text);
    }
    Ok(texts)
}

/// After `msg!(`: the key, a comma and the string literal.
fn one_text(after: &str) -> Option<(String, String)> {
    let after = after.trim_start();
    let key_end = after
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .unwrap_or(after.len());
    let key = &after[..key_end];
    if !key.starts_with(|ch: char| ch.is_ascii_alphabetic()) {
        return None;
    }
    let literal = after[key_end..]
        .trim_start()
        .strip_prefix(',')?
        .trim_start();
    let english = string_literal(literal.strip_prefix('"')?)?;
    Some((key.to_string(), english))
}

/// Whether a line's text before a `msg!` holds a `//` outside a string: the macro is a comment's.
fn in_comment(before: &str) -> bool {
    let mut in_string = false;
    let mut chars = before.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' if in_string => {
                chars.next();
            }
            '"' => in_string = !in_string,
            '/' if !in_string && chars.peek() == Some(&'/') => return true,
            _ => {}
        }
    }
    false
}

/// A Rust string's text up to its closing quote, its escapes undone (a `\` ending a line skips the
/// line break and the next line's leading spaces).
fn string_literal(text: &str) -> Option<String> {
    let mut plain = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(plain),
            '\\' => match chars.next()? {
                'n' => plain.push('\n'),
                't' => plain.push('\t'),
                'r' => plain.push('\r'),
                '0' => plain.push('\0'),
                'u' => {
                    let code: String = chars.by_ref().skip(1).take_while(|&c| c != '}').collect();
                    plain.push(char::from_u32(u32::from_str_radix(&code, 16).ok()?)?);
                }
                'x' => {
                    let code: String = chars.by_ref().take(2).collect();
                    plain.push(char::from(u8::from_str_radix(&code, 16).ok()?));
                }
                '\n' | '\r' => while chars.next_if(|next| next.is_whitespace()).is_some() {},
                other => plain.push(other),
            },
            other => plain.push(other),
        }
    }
    None
}

/// A plugin's language file of the language `suffix` names (`Eng`, `Rus`): `<Plugin>Eng.lng`, the
/// plugin's folder's name with its first letter capital (FAR's `AlignEng.lng`).
pub fn plugin_file(plugin: &str, suffix: &str) -> String {
    let mut chars = plugin.chars();
    let first = chars.next().map(|ch| ch.to_uppercase().to_string());
    format!(
        "{}{}{suffix}.lng",
        first.unwrap_or_default(),
        chars.as_str()
    )
}

/// The folder of a plugin's other languages' files in the repository (`plugins\<name>\lang`).
pub const PLUGIN_LANGUAGES_DIR: &str = "lang";

/// The English file named `name`: FAR's header, a note, a `Key="Text"` line for each key in order.
pub fn english_file(texts: &BTreeMap<String, String>, name: &str) -> String {
    let mut file = format!(
        "\u{feff}.Language=English,English\n\n\
         // Made from the code by `xtask package`: a text changed here is not shown,\n\
         // `{name}.custom` beside this file or in the program's settings replaces texts by key.\n\n",
    );
    for (key, english) in texts {
        file.push_str(&format!("{key}=\"{}\"\n", escape(english)));
    }
    file
}

/// FAR's escapes (`language.cpp`'s `ConvertString` undoes them).
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
#[path = "lng_tests.rs"]
mod tests;
