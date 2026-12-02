//! Checksums (FAR's Integrity Checker plugin, ADR-0035): the selected files' sums generated into hash
//! lists or shown, files checked against a list, the two panels' files compared by their sums, a file's
//! sum against the clipboard's. F11 > Checksums shows its menu on a panel of files (a disk's, or a
//! plugin's whose items are files); `check:list` validates a list; its settings are Options > Plugins
//! configuration > Checksums.

pub mod algorithm;
pub mod benchmark;
pub mod compare;
pub mod files;
pub mod generate;
pub mod list;
pub mod output;
pub mod progress;
pub mod results;
pub mod run;
pub mod settings;
#[cfg(windows)]
pub mod signature;
pub mod validate;

use std::path::{Path, PathBuf};

use nc_plugin_sdk::{
    Error, Host, Info, KeyAnswer, Menu, MenuItem, Plugin, Which, export_plugin, msg,
};

use crate::run::{error_title, tell};
use crate::settings::{Settings, TITLE};

/// The menu's commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Generate,
    ComparePanels,
    Validate,
    ValidateParams,
    CompareClipboard,
    VerifySignature,
    Benchmark,
}

/// The menu's lines in their order (Integrity Checker's `OpenW`), none for a separator: Validate's and
/// Compare With Clipboard only when one file is selected, Verify Digital Signature on Windows only.
pub fn menu_commands(one_file: bool) -> Vec<Option<Command>> {
    let mut commands = vec![Some(Command::Generate), Some(Command::ComparePanels)];
    if one_file {
        commands.extend([
            Some(Command::Validate),
            Some(Command::ValidateParams),
            Some(Command::CompareClipboard),
        ]);
    }
    if cfg!(windows) {
        commands.extend([None, Some(Command::VerifySignature)]);
    }
    commands.extend([None, Some(Command::Benchmark)]);
    commands
}

fn command_text(command: Command) -> &'static str {
    match command {
        Command::Generate => msg!(MenuGenerate, "&Generate Hashes").text(),
        Command::ComparePanels => msg!(MenuCompare, "Compare &Panels").text(),
        Command::Validate => msg!(MenuValidate, "&Validate Files").text(),
        Command::ValidateParams => msg!(MenuValidateParams, "Validate Files (params)").text(),
        Command::CompareClipboard => msg!(MenuClipboard, "Compare With &Clipboard").text(),
        Command::VerifySignature => msg!(MenuSignature, "Verify Digital &Signature").text(),
        Command::Benchmark => msg!(MenuBenchmark, "Run Benchmark").text(),
    }
}

/// The one file selected (or under the cursor with none selected): its path.
pub fn one_file(items: &[nc_plugin_sdk::PanelItem]) -> Option<PathBuf> {
    match items {
        [one] if !one.folder && !one.parent => (one.path.as_deref())
            .map(PathBuf::from)
            .filter(|path| path.is_file()),
        _ => None,
    }
}

/// The command line's text as a path: unquoted, under `folder` when relative.
pub fn command_path(command: &str, folder: Option<&Path>) -> PathBuf {
    let text = command.trim();
    let text = (text.strip_prefix('"'))
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(text);
    match folder {
        Some(folder) if Path::new(text).is_relative() => folder.join(text),
        _ => PathBuf::from(text),
    }
}

pub struct Checksums {
    host: Host,
    settings: Settings,
}

impl Checksums {
    /// F11's item: the menu on a panel of files, "Invalid panel type" on another.
    fn menu(&mut self) {
        if generate::panel_folder(&self.host).is_none() {
            let text = msg!(InvalidPanel, "Invalid panel type").text();
            tell(&self.host, error_title(), &[text], true);
            return;
        }
        let file = one_file(&self.host.selected_items(Which::Active));
        let commands = menu_commands(file.is_some());
        let items = (commands.iter())
            .map(|command| match command {
                Some(command) => MenuItem::new(command_text(*command)),
                None => MenuItem::separator(),
            })
            .collect();
        let menu = Menu::new(TITLE.text(), items).help("Contents");
        let Some(chosen) = self.host.menu(&menu).and_then(|chosen| chosen.item) else {
            return;
        };
        let (host, settings) = (&self.host, &mut self.settings);
        match (commands.get(chosen).copied().flatten(), file) {
            (Some(Command::Generate), _) => generate::generate(host, settings),
            (Some(Command::ComparePanels), _) => compare::compare_panels(host, settings),
            (Some(Command::CompareClipboard), Some(file)) => {
                compare::compare_clipboard(host, settings, &file);
            }
            (Some(Command::Validate), Some(file)) => {
                validate::validate(host, settings, &file, false, false);
            }
            (Some(Command::ValidateParams), Some(file)) => {
                validate::validate(host, settings, &file, true, false);
            }
            #[cfg(windows)]
            (Some(Command::VerifySignature), _) => signature::verify(host),
            (Some(Command::Benchmark), _) => benchmark::benchmark(host),
            _ => {}
        }
    }
}

impl Plugin for Checksums {
    fn new(host: Host) -> Self {
        let settings = Settings::load(&host);
        Self { host, settings }
    }

    fn info(&self) -> Info {
        Info {
            title: TITLE.to_string(),
            description: "Files' hashes generated, checked against hash lists, compared"
                .to_string(),
            author: "nova-commander".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    fn commands(&self) -> Vec<String> {
        vec![TITLE.to_string()]
    }

    fn run_command(&mut self, _index: usize) -> Result<Option<String>, String> {
        self.menu();
        Ok(None)
    }

    fn config_items(&self) -> Vec<String> {
        vec![TITLE.to_string()]
    }

    fn configure(&mut self, _index: usize) -> bool {
        let dialog = settings::dialog(&self.settings);
        let closed = self.host.dialog(&dialog);
        match settings::from_dialog(&self.settings, &closed) {
            Some(new) => {
                new.save(&self.host);
                self.settings = new;
                true
            }
            None => false,
        }
    }

    fn prefixes(&self) -> Vec<String> {
        self.settings.prefixes()
    }

    /// `check:list` (Integrity Checker's `OPEN_COMMANDLINE`): the list validated without its
    /// parameters; one that is none said so.
    fn open_command(
        &mut self,
        _prefix: &str,
        command: &str,
        folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        let path = command_path(command, folder);
        if !validate::validate(&self.host, &self.settings, &path, false, true) {
            let text = msg!(NotList, "File is not a valid hash list").text();
            tell(&self.host, error_title(), &[text], true);
        }
        Ok(KeyAnswer::default())
    }
}

export_plugin!(Checksums);

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
