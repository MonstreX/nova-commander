//! A help file (FAR's `lang_file` of `*.hlf`): its header's `.Language=Name,Description`, its
//! `.Options` and `.PluginContents`, then its topics. A file is UTF-8, its byte order mark skipped.
//! The file of a language is the one of the folder whose header names it, English when none does
//! (FAR's `OpenHelpFile`).

use std::path::{Path, PathBuf};

use super::EXTENSION;

/// The language FAR falls back to (`OpenHelpFile`'s `English`).
const ENGLISH: &str = "English";

/// The options of a file's header (FAR's `.Options TabSize=`, `CtrlColorChar=`, `CtrlStartPosChar=`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Options {
    /// A tab's width: 0 to 16, 8 when not given (FAR's `CtrlTabSize`).
    pub tab_size: usize,
    /// The character that starts a colour (`\hh`, `\-`); none when not given.
    pub color_char: Option<char>,
    /// The mark of where a paragraph's next lines start (FAR's `^<wrap>`); none when not given.
    pub start_pos: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            tab_size: 8,
            color_char: None,
            start_pos: None,
        }
    }
}

/// A help file read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpFile {
    /// The language's name in its header (`English`, `Russian`).
    pub language: String,
    pub description: String,
    /// A plugin's file: its line in Shift+F2's list of the plugins' help (`.PluginContents=`).
    pub plugin_contents: Option<String>,
    pub(super) options: Options,
    /// The lines from the first topic on.
    pub(super) lines: Vec<String>,
}

impl HelpFile {
    /// A file's text read; none without its `.Language` header (FAR's `open_impl`).
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let all: Vec<&str> = text.lines().collect();
        let start = (all.iter())
            .position(|line| line.starts_with('@'))
            .unwrap_or(all.len());
        let header = &all[..start];
        let (language, description) =
            param(header, "Language").map(|value| match value.split_once(',') {
                Some((name, description)) => (name.to_string(), description.to_string()),
                None => (value.clone(), String::new()),
            })?;
        let mut options = Options::default();
        if let Some(size) = param(header, "Options TabSize").and_then(|v| v.trim().parse().ok())
            && size <= 16
        {
            options.tab_size = size;
        }
        options.color_char = param(header, "Options CtrlColorChar").and_then(|v| v.chars().next());
        options.start_pos = param(header, "Options CtrlStartPosChar").filter(|v| !v.is_empty());
        Some(Self {
            language,
            description,
            plugin_contents: param(header, "PluginContents"),
            options,
            lines: all[start..]
                .iter()
                .map(|line| (*line).to_string())
                .collect(),
        })
    }

    /// The file at `path`; none when it cannot be read or has no header.
    pub fn read(path: &Path) -> Option<Self> {
        Self::parse(&String::from_utf8_lossy(&std::fs::read(path).ok()?))
    }

    /// The topics' names, as the file has them (aliases not among them).
    pub fn topics(&self) -> Vec<&str> {
        (self.lines.iter())
            .filter_map(|line| topic_name(line))
            .filter(|name| !name.contains('='))
            .collect()
    }

    /// Whether the file has `topic`, through an alias too (any case, as FAR's): the plugins' menus'
    /// Shift+F1 picks its topic by it, the tests check the topics the code names.
    pub fn has_topic(&self, topic: &str) -> bool {
        let wanted = self.resolve(topic);
        self.topics()
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&wanted))
    }

    /// The topic an alias stands for (FAR's `@Alias=Topic`), `topic` itself when it is none.
    pub(super) fn resolve(&self, topic: &str) -> String {
        let mut topic = topic.to_string();
        // An alias may name another; a loop of them ends where it started.
        for _ in 0..self.lines.len() {
            let alias = (self.lines.iter())
                .filter_map(|line| topic_name(line))
                .find_map(|name| {
                    let (from, to) = name.split_once('=')?;
                    (from.eq_ignore_ascii_case(&topic) && !to.is_empty()).then(|| to.to_string())
                });
            match alias {
                Some(to) if !to.eq_ignore_ascii_case(&topic) => topic = to,
                _ => break,
            }
        }
        topic
    }
}

/// A topic's line (`@Name`, `@Alias=Topic`): its name; none for another line, `@+`, `@-`, `@=`.
pub(super) fn topic_name(line: &str) -> Option<&str> {
    let name = line.strip_prefix('@')?.trim_end();
    (!name.is_empty() && !matches!(name.chars().next(), Some('+' | '-' | '=' | '@')))
        .then_some(name)
}

/// A header's `.Name=value` (FAR's `GetLangParam`: any case, the value's end trimmed).
fn param(header: &[&str], name: &str) -> Option<String> {
    let full = format!(".{name}");
    header.iter().find_map(|line| {
        let head = line.get(..full.len())?;
        if !head.eq_ignore_ascii_case(&full) {
            return None;
        }
        let rest = &line[full.len()..];
        let at = rest.find('=')?;
        Some(rest[at + 1..].trim_end().to_string())
    })
}

/// A language a help file of a folder gives (Options > Languages' help menu, FAR's `Name │
/// Description`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpLanguage {
    pub name: String,
    pub description: String,
    pub file: PathBuf,
}

/// The help files of `folder`, by language, one file each (the first by its name); a plugin's file
/// is none of them (FAR's `SelectLanguage` leaves `.PluginContents` out).
pub fn languages(folder: &Path) -> Vec<HelpLanguage> {
    let mut found: Vec<HelpLanguage> = help_files(folder)
        .into_iter()
        .filter_map(|path| {
            let file = HelpFile::read(&path)?;
            file.plugin_contents.is_none().then_some(HelpLanguage {
                name: file.language,
                description: file.description,
                file: path,
            })
        })
        .collect();
    found.sort_by_cached_key(|language| (language.name.to_lowercase(), language.file.clone()));
    found.dedup_by(|later, first| later.name.eq_ignore_ascii_case(&first.name));
    found
}

/// The help file of `language` in `folder`: the one whose header names it, else the English one,
/// else any (FAR's `open_lang_file_impl`).
pub fn open(folder: &Path, language: &str) -> Option<HelpFile> {
    let files: Vec<HelpFile> = (help_files(folder).iter())
        .filter_map(|path| HelpFile::read(path))
        .collect();
    let named =
        |name: &str| (files.iter()).position(|file| file.language.eq_ignore_ascii_case(name));
    let at = named(language)
        .or_else(|| named(ENGLISH))
        .or_else(|| files.len().checked_sub(1))?;
    files.into_iter().nth(at)
}

/// The `*.hlf` files of `folder`, by name.
fn help_files(folder: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = (std::fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && (path.extension()).is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION))
        })
        .collect();
    paths.sort();
    paths
}
