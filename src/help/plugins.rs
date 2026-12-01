//! The plugins' help contents (FAR's `__PluginContents__`, Shift+F2, `Help::ReadDocumentsHelp` with
//! `HIDX_PLUGINS`): a topic made of each plugin's help file's `.PluginContents`, sorted, each a link to
//! that file's contents.

use std::path::{MAIN_SEPARATOR, PathBuf};

use super::{CONTENTS, HelpFile, open};

/// The topic's name (FAR's own, never a file's).
pub const PLUGIN_CONTENTS: &str = "__PluginContents__";

/// The topic as a help file of its own: `title`, then for each folder of `folders` whose help file in
/// `language` (English when none) names its `.PluginContents`, a link to its contents.
pub fn plugins_contents(folders: &[PathBuf], language: &str, title: &str) -> Option<HelpFile> {
    let mut lines: Vec<String> = (folders.iter())
        .filter_map(|folder| {
            let name = open(folder, language)?.plugin_contents?;
            let folder = folder.to_string_lossy();
            // `@` ends a link's topic: doubled in it (review H1f).
            let folder = folder.trim_end_matches(MAIN_SEPARATOR).replace('@', "@@");
            let name = (name.replace('~', "~~").replace('#', "##")).replace('@', "@@");
            Some(format!("   ~{name}~@<{folder}{MAIN_SEPARATOR}>{CONTENTS}@"))
        })
        .collect();
    lines.sort_by_key(|line| line.to_lowercase());
    let title = title.replace('#', "##");
    let text = format!(
        ".Language=English,English\n\n@{PLUGIN_CONTENTS}\n$^#{title}#\n{}\n",
        lines.join("\n")
    );
    HelpFile::parse(&text)
}
