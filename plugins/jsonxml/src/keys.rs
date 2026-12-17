//! The panel's own keys (JSON Browser's): Shift+F7 objects as files or folders, Ctrl+F the entry's path
//! (pointer) to the command line, Ctrl+G its value there, Alt+Shift+Ins the selected entries' paths to
//! the clipboard, F3 on ".." the folder whole in the viewer, Alt+Shift+F3 the selected entries in one
//! viewer. What a key does is told here; the plugin does it with the host.

use nc_plugin_sdk::{Error, KeyAnswer, KeyGo, KeyPress, PanelKey, msg};

use crate::document::Document;
use crate::tree::Format;
use crate::viewing;

/// How much of a value Ctrl+G puts in the command line (JSON Browser's 1024 characters).
const LINE_CHARS: usize = 1024;

pub fn panel_keys() -> Vec<PanelKey> {
    vec![
        PanelKey::new("Shift+F7", msg!(KeyMode, "Mode").text()),
        PanelKey::new("Ctrl+F", ""),
        PanelKey::new("Ctrl+G", ""),
        PanelKey::new("Alt+Shift+Ins", ""),
        PanelKey::new("F3", ""),
        PanelKey::new("Alt+Shift+F3", msg!(KeyViewSelected, "ViewSel").text()),
    ]
}

/// What a key comes to.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Answer(KeyAnswer),
    /// This text to the clipboard.
    Clipboard(String),
    /// This text in the viewer, from a file named `name`, titled `title`.
    View {
        name: String,
        data: Vec<u8>,
        title: String,
    },
}

pub fn panel_key(document: &mut Document, path: &str, press: &KeyPress) -> Result<Action, Error> {
    let current = press.current.as_deref();
    let full = |name: Option<&str>| document.tree.path_in(path, name);
    Ok(match press.key.as_str() {
        "Shift+F7" => {
            document.as_files = !document.as_files;
            Action::Answer(KeyAnswer::reread())
        }
        "Ctrl+F" => line(document.pointer(&full(current))),
        "Ctrl+G" => match current {
            Some(name) => line(document.value_line(&full(Some(name)), LINE_CHARS)?),
            None => Action::Answer(KeyAnswer::default()),
        },
        "Alt+Shift+Ins" => {
            let targets = press.targets();
            let pointers: Vec<String> = match targets.is_empty() {
                true => vec![document.pointer(&full(None))],
                false => (targets.iter())
                    .map(|name| document.pointer(&full(Some(name))))
                    .collect(),
            };
            Action::Clipboard(pointers.join("\n"))
        }
        "F3" if current.is_none() => view_folder(document, path)?,
        "Alt+Shift+F3" => view_group(document, path, &press.targets())?,
        _ => Action::Answer(KeyAnswer::pass()),
    })
}

fn line(text: String) -> Action {
    Action::Answer(KeyAnswer {
        go: Some(KeyGo::CommandLine(text)),
        ..KeyAnswer::default()
    })
}

/// F3 on "..": the folder `path` whole, as the source has it.
fn view_folder(document: &Document, path: &str) -> Result<Action, Error> {
    let node = document.node(path)?;
    let name = match &document.tree.nodes[node].name {
        name if node == 0 || name.is_empty() => document.title.clone(),
        name => name.clone(),
    };
    let extension = document.extension(node);
    let name = match name.ends_with(extension) {
        true => name,
        false => format!("{name}{extension}"),
    };
    Ok(Action::View {
        name,
        data: document.bytes(node)?,
        title: viewed_title(document, path),
    })
}

/// Alt+Shift+F3: the entries `names` in one viewer.
fn view_group(document: &Document, path: &str, names: &[String]) -> Result<Action, Error> {
    if names.is_empty() {
        return Ok(Action::Answer(KeyAnswer::default()));
    }
    let extension = match document.tree.format {
        Format::Json => ".json",
        Format::Xml => ".xml",
    };
    Ok(Action::View {
        name: format!("{}{extension}", document.title),
        data: viewing::group(document, path, names)?,
        title: viewed_title(document, path),
    })
}

fn viewed_title(document: &Document, path: &str) -> String {
    format!("{}:{}", document.title, document.tree.path_in(path, None))
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
