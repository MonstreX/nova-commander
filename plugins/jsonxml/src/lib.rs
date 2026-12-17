//! JSON and XML documents as panels (U13d, after Michael Yutsis's JSON Browser for FAR, its behaviour, no
//! code): JSON's objects and arrays and XML's elements are folders, the values files with the value in
//! the description column. Opened by Enter on a `*.json` / `*.xml` (and their kin), Ctrl+PgDn on any
//! file that is either, the command line's `json:` / `xml:` (`file[:pointer]`, `clipboard:`) and F11's
//! "from the clipboard". Read-only: F3 views a value or (on "..") the folder whole, F5 copies values out
//! (a folder as files, or with Shift+F7's objects as files as one text). A big document is parsed with
//! the program's progress window and Esc, its values read from the file only when shown.

pub mod document;
pub mod json;
pub mod keys;
pub mod opening;
pub mod scan;
pub mod source;
pub mod tree;
pub mod value;
pub mod viewing;
pub mod xml;

use std::collections::HashMap;
use std::path::Path;

use nc_plugin_sdk::{
    ButtonSet, Error, ErrorKind, FileEntry, Host, Info, InfoLine, KeyAnswer, KeyGo, KeyPress,
    Message, OpenHow, PanelFlags, PanelKey, PanelMode, Plugin, SortBy, Which, export_plugin, msg,
};

use document::Document;
use opening::Named;
use scan::Failure;
use source::Source;
use tree::Format;

/// The plugin's name as the program's panels report it.
const PLUGIN: &str = "jsonxml";

/// The plugin.
pub struct JsonXml {
    host: Host,
    documents: HashMap<String, Document>,
    opened: u64,
    spool: viewing::Spool,
    /// A panel a command opened at a pointer: its instance and the path it goes to once open.
    going: Option<(String, String)>,
}

/// What opening a document came to.
enum Outcome {
    Panel(String),
    /// Not the plugin's (one JSON value, no folder to show).
    NotOurs,
    Failed(Vec<String>),
    Stopped,
}

impl JsonXml {
    fn title() -> &'static str {
        msg!(Title, "JSON and XML").text()
    }

    /// `source` parsed as `format` into a panel's document named `title`; `quiet` with no window.
    fn open_source(&mut self, source: Source, format: Format, title: &str, quiet: bool) -> Outcome {
        let host = self.host;
        let total = source.size();
        let mut tick = |done: u64| {
            if !quiet {
                host.progress(done, total, title);
            }
            !host.cancelled()
        };
        match opening::parse(source, format, &mut tick) {
            Ok(tree) => {
                self.opened += 1;
                let instance = format!("doc{}", self.opened);
                let document = Document::new(tree, title.to_string());
                self.documents.insert(instance.clone(), document);
                Outcome::Panel(instance)
            }
            Err(Failure::NoFolder) => Outcome::NotOurs,
            Err(Failure::Stopped) => Outcome::Stopped,
            Err(failure) => Outcome::Failed(opening::failure_lines(&failure).unwrap_or_default()),
        }
    }

    fn show_failure(&self, title: &str, lines: &[String]) {
        let mut all = vec![title];
        all.extend(lines.iter().map(String::as_str));
        // A message without buttons is the program's busy window, gone at once.
        let message = Message::new(Self::title(), &all)
            .warning()
            .button_set(ButtonSet::Ok);
        self.host.show(&message);
    }

    /// A command's document opened on a panel, going to `pointer` in it once open.
    fn open_named(
        &mut self,
        source: Source,
        title: &str,
        pointer: &str,
    ) -> Result<KeyAnswer, Error> {
        let format = match &source {
            Source::File(path) if !path.is_file() => {
                let text = msg!(NoFile, "There is no file \"{}\"").fill(&[&path.display()]);
                return Err(Error::new(ErrorKind::NotFound, text));
            }
            Source::File(path) => opening::sniff_file(path),
            Source::Memory(data) => opening::sniff(data),
        };
        let neither = || Error::new(ErrorKind::Other, neither(title));
        let format = format.ok_or_else(neither)?;
        match self.open_source(source, format, title, false) {
            Outcome::Panel(instance) => {
                if !pointer.trim().is_empty() {
                    let path = document::path_of_pointer(pointer);
                    self.going = Some((instance.clone(), path));
                }
                Ok(KeyAnswer {
                    go: Some(KeyGo::Open(instance)),
                    ..KeyAnswer::default()
                })
            }
            Outcome::NotOurs => Err(neither()),
            Outcome::Failed(lines) => {
                self.show_failure(title, &lines);
                Ok(KeyAnswer::default())
            }
            Outcome::Stopped => Ok(KeyAnswer::default()),
        }
    }

    fn clipboard_source(&self) -> Result<Source, String> {
        match self.host.clipboard() {
            Some(text) if !text.trim().is_empty() => Ok(Source::Memory(text.into_bytes())),
            _ => Err(msg!(NoClipboard, "The clipboard holds no text").to_string()),
        }
    }

    fn document(&self, instance: &str) -> Result<&Document, Error> {
        self.documents.get(instance).ok_or_else(not_open)
    }
}

fn not_open() -> Error {
    Error::new(
        ErrorKind::NotFound,
        msg!(NotOpen, "The document is not open"),
    )
}

fn neither(title: &str) -> String {
    msg!(Neither, "\"{}\" is neither JSON nor XML").fill(&[&title])
}

fn clipboard_title() -> String {
    msg!(ClipboardName, "clipboard").to_string()
}

/// The value beside the name in the medium and full modes and the descriptions' ones (JSON Browser's
/// description column).
fn modes() -> Vec<Option<PanelMode>> {
    let mode = |columns: &str, widths: &str| {
        let mut titles = vec![Some(msg!(ColumnName, "Name").to_string())];
        if columns.contains('S') {
            titles.push(Some(msg!(ColumnSize, "Size").to_string()));
        }
        titles.push(Some(msg!(ColumnValue, "Value").to_string()));
        Some(PanelMode {
            columns: columns.to_string(),
            widths: widths.to_string(),
            titles,
            ..PanelMode::default()
        })
    };
    let mut modes = vec![None; 10];
    modes[2] = mode("N,Z", "30%,0");
    modes[3] = mode("N,S,Z", "30%,10,0");
    modes[6] = mode("N,Z", "40%,0");
    modes[7] = mode("N,S,Z", "40%,10,0");
    modes
}

fn file_title(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl Plugin for JsonXml {
    fn new(host: Host) -> Self {
        Self {
            host,
            documents: HashMap::new(),
            opened: 0,
            spool: viewing::Spool::new(),
            going: None,
        }
    }

    fn info(&self) -> Info {
        Info {
            title: Self::title().to_string(),
            description:
                "JSON and XML documents as panels: objects and elements as folders, values as files"
                    .to_string(),
            author: "after JSON Browser by Michael Yutsis".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    fn commands(&self) -> Vec<String> {
        vec![msg!(FromClipboard, "JSON or XML from the clipboard").to_string()]
    }

    /// JSON Browser's "Parse JSON from Clipboard" (XML too).
    fn run_command(&mut self, _index: usize) -> Result<Option<String>, String> {
        let source = self.clipboard_source()?;
        let title = clipboard_title();
        let Source::Memory(data) = &source else {
            return Ok(None);
        };
        let Some(format) = opening::sniff(data) else {
            return Err(neither(&title));
        };
        match self.open_source(source, format, &title, false) {
            Outcome::Panel(instance) => Ok(Some(instance)),
            Outcome::NotOurs => Err(neither(&title)),
            Outcome::Failed(lines) => {
                self.show_failure(&title, &lines);
                Ok(None)
            }
            Outcome::Stopped => Ok(None),
        }
    }

    fn prefixes(&self) -> Vec<String> {
        vec!["json".to_string(), "xml".to_string()]
    }

    /// Every file: Enter takes its names, Ctrl+PgDn whatever starts as JSON or XML.
    fn file_masks(&self) -> Vec<String> {
        vec!["*".to_string()]
    }

    fn open_command(
        &mut self,
        _prefix: &str,
        command: &str,
        folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        let usage = || {
            let text = msg!(Usage, "json:file[:pointer] or json:clipboard:[pointer]");
            Error::new(ErrorKind::Other, text)
        };
        match opening::named(command, folder).ok_or_else(usage)? {
            Named::Clipboard { pointer } => {
                let source = self
                    .clipboard_source()
                    .map_err(|text| Error::new(ErrorKind::Other, text))?;
                self.open_named(source, &clipboard_title(), &pointer)
            }
            Named::File { path, pointer } => {
                let title = file_title(&path);
                self.open_named(Source::File(path), &title, &pointer)
            }
        }
    }

    fn open_file(
        &mut self,
        path: &Path,
        how: OpenHow,
        _folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        let takes = match how {
            OpenHow::Enter | OpenHow::Search => opening::enter_takes(path),
            OpenHow::PgDn => true,
            _ => false,
        };
        let Some(format) = opening::sniff_file(path).filter(|_| takes) else {
            return Ok(KeyAnswer::pass());
        };
        let quiet = how == OpenHow::Search;
        let title = file_title(path);
        Ok(
            match self.open_source(Source::File(path.to_path_buf()), format, &title, quiet) {
                Outcome::Panel(instance) => KeyAnswer {
                    go: Some(KeyGo::Open(instance)),
                    ..KeyAnswer::default()
                },
                Outcome::NotOurs => KeyAnswer::pass(),
                Outcome::Failed(_) if quiet => KeyAnswer::pass(),
                Outcome::Failed(lines) => {
                    self.show_failure(&title, &lines);
                    KeyAnswer::default()
                }
                Outcome::Stopped => KeyAnswer::default(),
            },
        )
    }

    /// A command's panel at a pointer: once the program has read its root (it opens a panel there), a
    /// synchro takes it on (as NetWay's start folder).
    fn list(&mut self, instance: &str, path: &str) -> Result<Vec<FileEntry>, Error> {
        let going = self.going.as_ref();
        if going.is_some_and(|(going, _)| going == instance) && matches!(path, "/" | "") {
            self.host.synchro().ask(0);
        }
        self.document(instance)?.list(path)
    }

    fn stat(&mut self, instance: &str, path: &str) -> Result<FileEntry, Error> {
        self.document(instance)?.stat(path)
    }

    fn read(
        &mut self,
        instance: &str,
        path: &str,
        offset: u64,
        buffer: &mut [u8],
    ) -> Result<usize, Error> {
        let document = self.documents.get_mut(instance).ok_or_else(not_open)?;
        document.read(path, offset, buffer)
    }

    fn panel_title(&self, instance: &str, path: &str) -> String {
        self.documents
            .get(instance)
            .map_or_else(String::new, |document| {
                let path = if path.is_empty() { "/" } else { path };
                format!("{}:{}:{path}", document.prefix(), document.title)
            })
    }

    fn panel_modes(&self, _instance: &str, _path: &str) -> Vec<Option<PanelMode>> {
        modes()
    }

    /// The document's order.
    fn panel_start_sort(&self, _instance: &str, _path: &str) -> Option<(SortBy, bool)> {
        Some((SortBy::Unsorted, false))
    }

    fn panel_info_lines(&self, instance: &str, path: &str) -> Vec<InfoLine> {
        let Some(document) = self.documents.get(instance) else {
            return Vec::new();
        };
        let format = match document.tree.format {
            Format::Json => "JSON",
            Format::Xml => "XML",
        };
        let place = document
            .file()
            .map_or_else(clipboard_title, |file| file.display().to_string());
        vec![
            InfoLine::new(msg!(InfoDocument, "Document"), place),
            InfoLine::new(msg!(InfoFormat, "Format"), format),
            InfoLine::new(
                msg!(InfoSize, "Size"),
                document.tree.source.size().to_string(),
            ),
            InfoLine::new(
                msg!(InfoNodes, "Nodes"),
                document.tree.nodes.len().to_string(),
            ),
            InfoLine::new(msg!(InfoPointer, "Path"), document.pointer(path)),
        ]
    }

    fn panel_flags(&self, _instance: &str) -> PanelFlags {
        PanelFlags {
            preserve_case: true,
            ..PanelFlags::default()
        }
    }

    fn panel_keys(&self, _instance: &str) -> Vec<PanelKey> {
        keys::panel_keys()
    }

    fn panel_key(
        &mut self,
        instance: &str,
        path: &str,
        press: &KeyPress,
    ) -> Result<KeyAnswer, Error> {
        let document = self.documents.get_mut(instance).ok_or_else(not_open)?;
        match keys::panel_key(document, path, press)? {
            keys::Action::Answer(answer) => Ok(answer),
            keys::Action::Clipboard(text) => {
                self.host.set_clipboard(&text);
                Ok(KeyAnswer::default())
            }
            keys::Action::View { name, data, title } => {
                let file = self.spool.write(&name, &data)?;
                self.host.view_titled(&file, &title, true);
                Ok(KeyAnswer::default())
            }
        }
    }

    fn panel_format(&self, instance: &str, _path: &str) -> String {
        self.documents
            .get(instance)
            .map_or_else(String::new, |document| document.prefix().to_string())
    }

    fn close_panel(&mut self, instance: &str) {
        self.documents.remove(instance);
    }

    /// A command's pointer gone to once its panel is open: a folder, or a file's folder with the cursor
    /// on it.
    fn synchro(&mut self, _param: u64) {
        let Some((instance, path)) = self.going.take() else {
            return;
        };
        let Some(document) = self.documents.get(&instance) else {
            return;
        };
        let (folder, cursor) = match document.place(&path) {
            Ok(place) => place,
            Err(error) => {
                self.host.message(Self::title(), &[&error.message]);
                return;
            }
        };
        let ours_at_root = |which: &Which| {
            self.host.panel(*which).is_some_and(|state| {
                let ours = (state.plugin.as_deref()).is_some_and(|name| name == PLUGIN);
                ours && matches!(state.folder.as_str(), "/" | "")
            })
        };
        // Refused, the panel stays at the root.
        if let Some(which) = [Which::Active, Which::Passive]
            .iter()
            .find(|which| ours_at_root(which))
        {
            self.host.set_folder(*which, &folder, cursor.as_deref());
        }
    }
}

export_plugin!(JsonXml);

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
