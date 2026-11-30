//! FAR's language files (`far/language.cpp`): the header's `.Language=Name,Description`, then the
//! texts; this program reads them by key (`Key="Text"`, FAR's labelled line, and FAR's `//[Key]` before
//! a `"Text"`), FAR's escapes undone. A file is UTF-8, its byte order mark skipped. The language named
//! is the file whose header names it, English when none does (FAR's `OpenLangFile`); `<file>.custom` in
//! the settings' folder, then beside the file, puts its texts over the file's (FAR's `LoadCustomStrings`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{ENGLISH, Place};

/// The language files' extension (FAR's `*.lng`).
const EXTENSION: &str = "lng";
/// The English file's name: the one a `.custom` for English is named after, the file there or not.
pub const ENGLISH_FILE: &str = "NovaEng.lng";

/// A language a file in the program's folder gives: its name and its description (Options >
/// Languages shows both, FAR's `Name │ Description`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    pub name: String,
    pub description: String,
    /// The file; none for English with no file (its texts are the code's).
    pub file: Option<PathBuf>,
}

/// The languages of the files in `folder`, by name, English always among them (its texts are the
/// code's, its file there or not); a file without a header is no language (FAR's `open_impl`).
pub fn languages(folder: &Path) -> Vec<Language> {
    let mut found: Vec<Language> = (std::fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && (path.extension()).is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION))
        })
        .filter_map(|path| {
            let (name, description) = header(&read(&path)?)?;
            Some(Language {
                name,
                description,
                file: Some(path),
            })
        })
        .collect();
    if !found.iter().any(|language| is_english(&language.name)) {
        found.push(Language {
            name: ENGLISH.to_string(),
            description: ENGLISH.to_string(),
            file: None,
        });
    }
    // One file per language, the first by its file's name (FAR's menu keeps the first too).
    found.sort_by_cached_key(|language| (language.name.to_lowercase(), language.file.clone()));
    found.dedup_by(|later, first| later.name.eq_ignore_ascii_case(&first.name));
    found
}

pub(super) fn is_english(name: &str) -> bool {
    name.eq_ignore_ascii_case(ENGLISH)
}

/// The texts of `language` by key: its file's (English's are the code's, so none), the `.custom`
/// ones over them; `None` when nothing replaces the code's English. A language with no file is
/// English (FAR's); a file that cannot be read is an error to tell. `english` names the English
/// file a `.custom` for English is named after when the folder has none (a plugin's: none, so the
/// program's own `NovaEng.lng.custom` never reaches a plugin).
pub fn texts(
    place: &Place,
    language: &str,
    english: Option<&str>,
) -> Result<Option<HashMap<String, String>>, String> {
    let found = languages(&place.program);
    let chosen = (found
        .iter()
        .find(|one| one.name.eq_ignore_ascii_case(language)))
    .or_else(|| found.iter().find(|one| is_english(&one.name)));
    let file = chosen.and_then(|one| one.file.clone());
    let mut texts = HashMap::new();
    if let Some(file) = &file
        && !chosen.is_some_and(|one| is_english(&one.name))
    {
        let text = read(file).ok_or_else(|| {
            crate::lang::msg!(LangCannotRead, "Cannot read {0}").fill(&[&file.display()])
        })?;
        texts = by_key(&text);
    }
    let Some(name) = (file.as_deref().and_then(Path::file_name))
        .map(std::ffi::OsStr::to_os_string)
        .or_else(|| english.map(Into::into))
    else {
        return Ok((!texts.is_empty()).then_some(texts));
    };
    let mut custom_name = name;
    custom_name.push(".custom");
    // The settings' last: its texts win over those beside the program (FAR's order).
    for folder in [&place.program, &place.settings] {
        if let Some(text) = read(&folder.join(&custom_name)) {
            texts.extend(by_key(&text));
        }
    }
    Ok((!texts.is_empty()).then_some(texts))
}

/// A file's text, UTF-8 (a broken byte as U+FFFD), its byte order mark left out.
fn read(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    Some(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

/// The header's `.Language=Name,Description` before the first text (FAR's `GetLangParam`); the
/// description is the name when none is written.
fn header(text: &str) -> Option<(String, String)> {
    const PARAMETER: &str = ".language";
    for line in text.lines().map(str::trim) {
        if line.starts_with('"') {
            return None;
        }
        let Some(head) = line.get(..PARAMETER.len()) else {
            continue;
        };
        let Some((_, value)) = line.split_once('=') else {
            continue;
        };
        if head.eq_ignore_ascii_case(PARAMETER) {
            let value = value.trim_end();
            let (name, description) = value.split_once(',').unwrap_or((value, value));
            let name = name.trim();
            return (!name.is_empty()).then(|| (name.to_string(), description.trim().to_string()));
        }
    }
    None
}

/// The texts of a file by key: `Key="Text"`, or `//[Key]` and the `"Text"` after it (FAR's
/// `parse_lng_line` with labels), FAR's escapes undone; a text without a key is left out.
pub fn by_key(text: &str) -> HashMap<String, String> {
    let mut texts = HashMap::new();
    let mut label: Option<&str> = None;
    for line in text.lines().map(str::trim) {
        if let Some(quoted) = line.strip_prefix('"') {
            if let Some(key) = label.take() {
                texts.insert(
                    key.to_string(),
                    unescape(quoted.strip_suffix('"').unwrap_or(quoted)),
                );
            }
        } else if let Some(key) = (line.strip_prefix("//[")).and_then(|rest| rest.strip_suffix(']'))
        {
            label = Some(key);
        } else if let Some((key, value)) = labelled(line) {
            texts.insert(key.to_string(), unescape(value));
        }
    }
    texts
}

/// `Key = "Text"`: the key (starting with a letter) and the text between its quotes.
fn labelled(line: &str) -> Option<(&str, &str)> {
    if !line.starts_with(|first: char| first.is_alphabetic()) {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
    let key = key.trim();
    (!key.is_empty()).then_some((key, value))
}

/// FAR's escapes undone (`ConvertString`): `\\`, `\"`, `\n`, `\r`, `\b`, `\t` and `""`; another
/// backslash stays.
fn unescape(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let escaped = match (ch, chars.peek()) {
            ('\\', Some('\\')) => Some('\\'),
            ('\\', Some('"')) | ('"', Some('"')) => Some('"'),
            ('\\', Some('n')) => Some('\n'),
            ('\\', Some('r')) => Some('\r'),
            ('\\', Some('b')) => Some('\u{8}'),
            ('\\', Some('t')) => Some('\t'),
            _ => None,
        };
        match escaped {
            Some(plain_char) => {
                chars.next();
                plain.push(plain_char);
            }
            None => plain.push(ch),
        }
    }
    plain
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
