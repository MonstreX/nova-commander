//! HlfViewer (FAR's hlfviewer, `far-source/plugins/hlfviewer`): for those who write help files. In
//! the editor its key (F1 by default, "Process editor hotkey") or its item of the editor's F11 menu
//! (there only when the key is off) shows the topic the cursor is in, as the help shows it: the file as
//! last saved, with its changes (a copy in a temporary file) or saved first ("Style"). A file is a
//! help file when its first three lines have `.Language=` and a topic follows ("Check by file mask"
//! limits it to its mask's files, which take the key in any case). `hlf:` in the command line shows a
//! file's topic, the program's or a plugin's ([`command`]). FAR's settings by FAR's names, its texts
//! (`HlfViewerEng.lng`), its "Configure" dialog ([`options`]).

use std::path::{Path, PathBuf};

use nc_plugin_sdk::{Error, Host, Info, KeyAnswer, Plugin, api, export_plugin, msg};

pub mod command;
pub mod options;
pub mod topic;

use command::Asked;
use options::{Options, Style, TITLE};

/// The topic shown when none is found (FAR's `MDefaultTopic`).
const CONTENTS: &str = "Contents";

pub struct HlfViewer {
    host: Host,
}

/// The link of `topic` in the help file `file` (`<file>topic`, FAR's `FHELP_CUSTOMFILE`).
fn file_link(file: &Path, topic: Option<&str>) -> String {
    format!("<{}>{}", file.display(), topic.unwrap_or(CONTENTS))
}

impl HlfViewer {
    /// The program's folder (FAR's `%FARHOME%`): its plugins' folder's.
    fn program(&self) -> PathBuf {
        let folder = self.host.folder();
        folder
            .parent()
            .and_then(Path::parent)
            .map_or(folder.clone(), Path::to_path_buf)
    }

    /// Whether `file` is of the mask, or the mask is not checked (FAR's `CheckExtension`).
    fn of_mask(&self, options: &Options, file: &Path) -> bool {
        if !options.check_mask || options.mask.is_empty() {
            return true;
        }
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        (self
            .host
            .match_masks(&options.mask, &name.unwrap_or_default()))
        .unwrap_or(false)
    }

    /// The editor's line `at`.
    /// The editor's line `at`; none once the user stopped the call (Esc in its waiting window: review
    /// R1v F3, a long file was read to its end whatever the user did).
    fn line(&self, at: usize) -> Option<String> {
        if self.host.cancelled() {
            return None;
        }
        self.host.editor_line(Some(at)).map(|line| line.text)
    }

    fn editor_file(&self) -> PathBuf {
        PathBuf::from(self.host.editor_file_name().unwrap_or_default())
    }

    /// Whether the editor has a help file (FAR's `IsHlf`).
    fn is_help(&self, options: &Options) -> bool {
        if options.check_mask && !self.of_mask(options, &self.editor_file()) {
            return false;
        }
        let lines = self.host.editor_info().map_or(0, |info| info.lines);
        topic::looks_like_help(&mut |at| self.line(at), lines)
    }

    /// The topic of the help file `file` shown (FAR's `ShowHelp`): not a file of the mask unless typed
    /// in the command line (`typed`).
    fn show(&self, options: &Options, file: &Path, topic: Option<&str>, typed: bool) -> bool {
        (typed || self.of_mask(options, file)) && self.host.show_help(&file_link(file, topic))
    }

    /// The topic the cursor is in shown as the style says (FAR's `ShowCurrentHelpTopic`); false when
    /// "modified" finds no topic in a saved file, so the key is the editor's.
    fn show_current(&self, options: &Options) -> bool {
        let Some(info) = self.host.editor_info() else {
            return false;
        };
        let file = self.editor_file();
        let saved = info.state & api::STATE_SAVED != 0;
        let mut read = |at| self.line(at);
        let up = topic::find_topic(&mut read, info.line, info.lines, false);
        // Stopped while the topic was looked for: nothing shown, nothing saved.
        if self.host.cancelled() {
            return true;
        }
        match options.style {
            Style::Modified if !saved => {
                self.show_copy(options, info.lines, up.as_deref());
            }
            Style::Modified => {
                let Some(topic) =
                    up.or_else(|| topic::find_topic(&mut read, info.line, info.lines, true))
                else {
                    return false;
                };
                self.show(options, &file, Some(&topic), false);
            }
            Style::SaveFirst if !saved => {
                // FAR's `ECTL_SAVEFILE` is the editor's F2; the next request waits for the save.
                self.host.editor_process_input("F2");
                self.host.editor_info();
                self.show(options, &file, up.as_deref(), false);
            }
            Style::Saved | Style::SaveFirst => {
                self.show(options, &file, up.as_deref(), false);
            }
        }
        true
    }

    /// FAR's `ShowHelpFromTempFile`: the editor's text in a temporary help file, shown at `topic`,
    /// the file removed once the help is closed.
    fn show_copy(&self, options: &Options, lines: usize, topic: Option<&str>) {
        let mut text = String::from("\u{feff}");
        for at in 0..lines {
            // Stopped: no copy, no help.
            let Some(line) = self.line(at) else {
                return;
            };
            text.push_str(&line);
            text.push_str("\r\n");
        }
        let Some(path) = temporary(&std::env::temp_dir(), &text) else {
            return;
        };
        self.show(options, &path, topic, false);
        let _ = std::fs::remove_file(&path);
    }

    /// `hlf:` as asked (FAR's `OpenW` with `OPEN_COMMANDLINE`), `current` the folder for a name
    /// without one.
    fn open(&self, asked: Asked, current: &Path) {
        let options = Options::read(&self.host);
        let program = self.program();
        match asked {
            Asked::Usage => {
                self.host.show_help("cmd");
            }
            Asked::Program(topic) => {
                self.host.show_help(&format!(":{topic}"));
            }
            Asked::Plugin(name, topic) => {
                let folder = program.join("plugins").join(name);
                let link = format!(
                    "<{}{}>{}",
                    folder.display(),
                    std::path::MAIN_SEPARATOR,
                    topic.as_deref().unwrap_or(CONTENTS)
                );
                self.host.show_help(&link);
            }
            Asked::File(name, topic) => match command::locate(&name, current, &program) {
                Some(file) => {
                    self.show(&options, &file, topic.as_deref(), true);
                }
                // No such file: with a topic the help says it cannot open it; a name alone is the
                // program's topic (FAR's `FHELP_FARHELP` with the name typed).
                None if topic.is_some() => {
                    self.show(&options, &current.join(&name), topic.as_deref(), true);
                }
                None => {
                    self.host.show_help(&format!(":{name}"));
                }
            },
        }
    }
}

/// A new temporary help file with `text` in `folder` (FAR's `MkTemp` with `HLF`), only its owner's and
/// under a name nobody foresees (review R1v C6: the unsaved text was readable by everyone, and its
/// hundred names could be taken first); none when it cannot be written.
fn temporary(folder: &Path, text: &str) -> Option<PathBuf> {
    use std::io::Write as _;
    let (path, mut file) = nc_plugin_sdk::system::temp_file_in(folder, "HLF", ".hlf").ok()?;
    match file.write_all(text.as_bytes()) {
        Ok(()) => Some(path),
        Err(_) => {
            let _ = std::fs::remove_file(&path);
            None
        }
    }
}

impl Plugin for HlfViewer {
    fn new(host: Host) -> Self {
        Self { host }
    }

    fn info(&self) -> Info {
        Info {
            title: "HlfViewer".to_string(),
            description:
                "Help files shown as the help shows them, from the editor and the command line"
                    .to_string(),
            author: "FAR Group's plugin, ported".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    fn editor_items(&self) -> Vec<String> {
        match Options::read(&self.host).process_key {
            true => Vec::new(),
            false => vec![msg!(ShowHelpTopic, "HlfViewer: show current help topic").to_string()],
        }
    }

    fn run_editor_item(&mut self, _index: usize) -> Result<(), String> {
        let options = Options::read(&self.host);
        if self.is_help(&options) {
            self.show_current(&options);
        } else {
            let text = msg!(NotAnHlf, "The file opened in the editor is not an HLF file");
            self.host.message(TITLE.text(), &[text.text()]);
        }
        Ok(())
    }

    fn editor_first_keys(&self) -> Vec<String> {
        let options = Options::read(&self.host);
        match options.process_key {
            true => vec![options.key],
            false => Vec::new(),
        }
    }

    /// FAR's `ProcessEditorInputW`: its key in a help file (or one of the mask) shows the topic; any
    /// other key, or no topic shown, goes back to the editor.
    fn editor_key(&mut self, key: &str) {
        let options = Options::read(&self.host);
        let ours = options.process_key && key.eq_ignore_ascii_case(&options.key);
        let help = ours
            && (self.is_help(&options)
                || (options.check_mask && self.of_mask(&options, &self.editor_file())));
        if !(help && self.show_current(&options)) {
            self.host.editor_process_input(key);
        }
    }

    fn config_items(&self) -> Vec<String> {
        vec![TITLE.to_string()]
    }

    fn configure(&mut self, _index: usize) -> bool {
        Options::configure(&self.host)
    }

    fn prefixes(&self) -> Vec<String> {
        vec!["hlf".to_string()]
    }

    fn open_command(
        &mut self,
        _prefix: &str,
        command: &str,
        folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        // No folder (a panel not on a disk): the program's current folder, as FAR's.
        let current = folder
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| self.program());
        self.open(command::parse(command), &current);
        Ok(KeyAnswer::default())
    }
}

export_plugin!(HlfViewer);

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
