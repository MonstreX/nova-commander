//! DBF tables (FAR's LookDBF, U6): dBase III / IV / 5, FoxPro and Visual FoxPro tables in a window of
//! the plugin's own (API 17, ADR-0038) - shown, searched, edited, exported. Opened from the plugin
//! commands menu (F11) on the panel's file, from the command line (`dbf:[/d] [/e] [/n] [/m] file`) and
//! by F3 on a `*.dbf`; the quick view shows its first records.

pub mod columns;
pub mod config;
pub mod dates;
pub mod edit;
pub mod export;
pub mod exporting;
pub mod find;
pub mod finding;
pub mod forms;
pub mod info;
pub mod keys;
pub mod line;
pub mod look;
pub mod memo;
pub mod numbers;
pub mod out;
pub mod records;
pub mod screen;
pub mod search;
pub mod set;
pub mod setup;
pub mod table;
pub mod template;
pub mod value;
pub mod window;
pub mod write;

#[cfg(test)]
pub(crate) mod fixture;

use std::path::{Path, PathBuf};

use nc_plugin_sdk::{
    Error, Frame, Host, Info, KeyAnswer, OpenHow, Plugin, Viewed, Which, export_plugin, msg,
};

use look::{Look, Options, chars_of};

/// The plugin.
pub struct Dbf {
    host: Host,
}

impl Dbf {
    /// `name` in `folder` when it has none of its own.
    fn full(name: &str, folder: Option<&Path>) -> PathBuf {
        let path = PathBuf::from(name);
        match folder {
            Some(folder) if path.is_relative() => folder.join(path),
            _ => path,
        }
    }
}

impl Plugin for Dbf {
    fn new(host: Host) -> Self {
        Self { host }
    }

    fn info(&self) -> Info {
        Info {
            title: "DBF tables".to_string(),
            description:
                "dBase, FoxPro and Visual FoxPro tables shown, searched, edited and exported"
                    .to_string(),
            author: "after LookDBF by Alexei Boltunov and Andrew Nefedkin".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    fn commands(&self) -> Vec<String> {
        vec![msg!(Title, "DBF tables").text().to_string()]
    }

    /// F11 on a disk's panel: its current file (LookDBF's `OPEN_PLUGINSMENU`).
    fn run_command(&mut self, _index: usize) -> Result<Option<String>, String> {
        let Some(panel) = self.host.panel(Which::Active) else {
            return Ok(None);
        };
        if panel.plugin.is_some() || panel.items == 0 {
            return Ok(None);
        }
        let items = self.host.panel_items(Which::Active);
        let Some(item) = items.get(panel.current).filter(|item| !item.folder) else {
            return Ok(None);
        };
        let path = (item.path.as_ref())
            .map_or_else(|| Path::new(&panel.folder).join(&item.name), PathBuf::from);
        window::show(&self.host, &path, Options::default());
        Ok(None)
    }

    fn config_items(&self) -> Vec<String> {
        vec![msg!(Title, "DBF tables").text().to_string()]
    }

    fn configure(&mut self, _index: usize) -> bool {
        setup::configure(&self.host).is_some()
    }

    fn prefixes(&self) -> Vec<String> {
        vec!["dbf".to_string()]
    }

    fn view_masks(&self) -> Vec<String> {
        vec!["*.dbf".to_string()]
    }

    fn open_command(
        &mut self,
        _prefix: &str,
        command: &str,
        folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        let (options, name) = Options::parse(command);
        if !name.is_empty() {
            window::show(&self.host, &Self::full(&name, folder), options);
        }
        Ok(KeyAnswer::default())
    }

    fn open_file(
        &mut self,
        path: &Path,
        how: OpenHow,
        _folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        if how != OpenHow::View {
            return Ok(KeyAnswer::pass());
        }
        window::show(&self.host, path, Options::default());
        Ok(KeyAnswer::default())
    }

    /// The quick view: the table's first records as its window shows them.
    fn quick_view(&mut self, path: &Path, frame: &mut Frame<'_>) -> Viewed {
        let size = (usize::from(frame.width), usize::from(frame.height));
        // Read only: a glance never holds the table for writing (review M4).
        let options = Options {
            look_only: true,
            ..Options::default()
        };
        let Ok(mut look) = Look::open(path, options, size) else {
            return Viewed::Pass;
        };
        look.apply(&config::Config::load(&|key| self.host.setting(key)), false);
        let bytes: Vec<u8> = (0..=255).collect();
        let text = self.host.decode(look.coding.page(), &bytes);
        look.chars = chars_of(text.as_deref());
        self.host.colors(&screen::COLORS);
        look.draw(frame);
        Viewed::Drawn
    }
}

export_plugin!(Dbf);
