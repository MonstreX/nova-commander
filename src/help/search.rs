//! F7's search through a help file (FAR's `Help::Search`): every topic but the contents whose title
//! (its `$` lines) or text has a line the matcher takes, as a link under the text searched for.

use super::CONTENTS;
use super::file::{HelpFile, topic_name};
use super::layout::Page;

impl HelpFile {
    /// The topics with a line `matches` takes, laid out at `width` under `title` (the text searched
    /// for), the title fixed at the top.
    pub fn search(&self, title: &str, matches: &dyn Fn(&str) -> bool, width: usize) -> Page {
        let mut lines = vec![format!("^ #{}#", escape(title))];
        let mut topic: Option<&str> = None;
        let mut entry = String::new();
        for line in &self.lines {
            let line = line.trim_end();
            if let Some(name) = topic_name(line).filter(|name| !name.contains('=')) {
                entry.clear();
                topic = (!name.trim().eq_ignore_ascii_case(CONTENTS)).then_some(name.trim());
            } else if topic.is_some() && line.len() > 1 && line.starts_with('$') {
                entry.extend(line[1..].chars().filter(|&ch| ch != '#'));
            }
            if let Some(name) = topic
                && !entry.is_empty()
                && matches(line)
            {
                lines.push(format!(
                    "   ~{}~@{}@",
                    escape(entry.trim()),
                    name.replace('@', "@@")
                ));
                topic = None;
                entry.clear();
            }
        }
        Page::new(lines, 1, width, None)
    }
}

/// A text shown as it is: its marks doubled.
fn escape(text: &str) -> String {
    text.replace('~', "~~")
        .replace('#', "##")
        .replace('@', "@@")
}
