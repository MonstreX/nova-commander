//! Windows' registry on a panel (U13e, after Michael Yutsis's Registry Browser for FAR, its behaviour, no
//! code; ADR-0041): keys are folders, values files with the value in the description column. F3 shows a
//! value as text or a key as a `.reg` file, F4 edits a value by its type, Shift+F4 makes one, Ctrl+A
//! changes its type, F7 makes a key, Shift+F6 renames, F8 deletes, F5 and F6 go to another key or to the
//! disk (a `.reg` file or the values as files) and back, Shift+F3 shows the 32-bit view. What the user's
//! rights refuse is done as administrator once agreed. The command line's `reg:key` (`reg32:`, `reg64:`)
//! opens a key, F11 the registry and a `.reg` file's import.
//!
//! Windows only: on other systems the crate is empty and no plugin is built.
#![cfg(windows)]

pub mod admin;
pub mod asking;
pub mod data;
pub mod files;
pub mod keys;
pub mod moving;
pub mod names;
pub mod opening;
pub mod regfile;
pub mod store;
pub mod work;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use nc_plugin_sdk::{
    Error, ErrorKind, FileEntry, GetMode, GetRequest, Host, Info, InfoLine, KeyAnswer, KeyGo,
    KeyPress, PanelFlags, PanelKey, PanelMode, Plugin, PutRequest, Which, export_plugin, msg,
};

use asking::{Screen, title};
use files::Edited;
use names::{Place, Target};
use opening::Address;
use store::Store;
use work::{Work, told};

/// The plugin's name as the program's panels report it.
const PLUGIN: &str = "registry";
/// A panel: the registry's view it shows, the folder listed last.
#[derive(Debug, Clone)]
struct Shown {
    store: Store,
    folder: String,
}

/// Where a panel goes once the program is at it: the folder, the entry under the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Going {
    /// The folder the panel is at now.
    from: String,
    folder: String,
    cursor: Option<String>,
}

/// The plugin.
pub struct Registry {
    host: Host,
    panels: HashMap<String, Shown>,
    opened: u64,
    /// A panel just opened and where it goes after its first listing.
    starting: Option<(String, Going)>,
    going: Option<Going>,
    /// The editor's copies by their paths.
    edited: HashMap<PathBuf, Edited>,
}

/// A panel's place as its calls need it.
fn placed(path: &str) -> Result<Option<Place>, Error> {
    names::folder(path).map_err(|_| told(&std::io::ErrorKind::NotFound.into(), path))
}

/// The key the panel is at: at its top nothing can be changed.
fn key_at(path: &str) -> Result<Place, Error> {
    placed(path)?.ok_or_else(|| {
        let text = msg!(NoKeyHere, "Open a key first: there are only root keys here");
        Error::new(ErrorKind::Unsupported, text)
    })
}

/// The folder and the entry's name of the panel's path `path`.
fn entry_at(path: &str) -> Result<(Place, &str), Error> {
    let (folder, name) = names::entry(path);
    Ok((key_at(folder)?, name))
}

impl Registry {
    fn open(&mut self, store: Store) -> String {
        self.opened += 1;
        let instance = format!("reg{}", self.opened);
        let shown = Shown {
            store,
            folder: "/".to_string(),
        };
        self.panels.insert(instance.clone(), shown);
        instance
    }

    /// The registry of the panel: the system's own view for one reached from the history.
    fn store(&self, instance: &str) -> Store {
        self.panels
            .get(instance)
            .map_or(opening::NATIVE, |shown| shown.store)
    }

    /// The address opened on a panel: at its key, or with the cursor on its value.
    fn open_at(&mut self, address: Address) -> Result<KeyAnswer, Error> {
        let store = address.store;
        let going = match &address.place {
            None => None,
            Some(place) => Some(start(store, place)?),
        };
        let instance = self.open(store);
        self.starting = going.map(|going| (instance.clone(), going));
        Ok(KeyAnswer::go(KeyGo::Open(instance)))
    }

    /// F11's import: the file asked for.
    fn import(&self) -> Result<(), Error> {
        let title = msg!(ImportTitle, "Import a .reg file").text();
        let folder = self.host.panel(Which::Active);
        let folder = folder.map_or_else(PathBuf::new, |panel| panel.disk_folder.into());
        let current = self.host.selected_items(Which::Active).into_iter().next();
        let offered = current
            .map(|item| item.name)
            .filter(|name| name.to_lowercase().ends_with(".reg"))
            .unwrap_or_default();
        let prompt = msg!(ImportPath, "The file:").text();
        let Some(typed) = self.host.input(title, prompt, &offered) else {
            return Ok(());
        };
        let path = folder.join(typed.trim().trim_matches('"'));
        let screen = Screen(self.host);
        Work::new(opening::NATIVE, &screen).import(&path)
    }
}

fn no_key(text: &str) -> Error {
    let text = msg!(NoSuchKey, "It names no key of the registry: \"{0}\"").fill(&[&text]);
    Error::new(ErrorKind::NotFound, text)
}

/// Where the panel goes for `place`: the key, or the key a value of this name is in.
fn start(store: Store, place: &Place) -> Result<Going, Error> {
    let going = |key: &Place, cursor| Going {
        from: "/".to_string(),
        folder: key.folder(),
        cursor,
    };
    if store.has_key(place) {
        return Ok(going(place, None));
    }
    if let Some((parent, name)) = place.parent()
        && store
            .value(&parent, name)
            .is_ok_and(|value| value.is_some())
    {
        return Ok(going(&parent, Some(store.value_shown(&parent, name))));
    }
    Err(told(&std::io::ErrorKind::NotFound.into(), &place.text()))
}

/// What the user left is no failure.
fn left_alone<T: Default>(result: Result<T, Error>) -> Result<T, Error> {
    match result {
        Err(error) if error.kind == ErrorKind::Cancelled => Ok(T::default()),
        result => result,
    }
}

/// The `.reg` file's name F5 offers: the one entry's, or the key's they are in.
fn reg_name(place: &Place, names: &[String]) -> String {
    let name = match names {
        [name] => name.as_str(),
        _ => place.name(),
    };
    format!("{}.reg", names::file_name(name))
}

/// The value beside the name, with its type, in the modes FAR's Registry Browser has its own.
fn modes() -> Vec<Option<PanelMode>> {
    let mode = |columns: &str, widths: &str| {
        let titles = columns.split(',').map(|column| {
            Some(match column {
                "N" => msg!(ColumnName, "Name").to_string(),
                "C0" => msg!(ColumnType, "Type").to_string(),
                "DM" => msg!(ColumnWritten, "Written").to_string(),
                _ => msg!(ColumnValue, "Value").to_string(),
            })
        });
        Some(PanelMode {
            columns: columns.to_string(),
            widths: widths.to_string(),
            titles: titles.collect(),
            ..PanelMode::default()
        })
    };
    let mut modes = vec![None; 10];
    modes[3] = mode("N,C0,Z", "35%,13,0");
    modes[6] = mode("N,Z", "40%,0");
    modes[7] = mode("N,C0,Z,DM", "30%,13,0,14");
    modes
}

impl Plugin for Registry {
    fn new(host: Host) -> Self {
        Self {
            host,
            panels: HashMap::new(),
            opened: 0,
            starting: None,
            going: None,
            edited: HashMap::new(),
        }
    }

    fn info(&self) -> Info {
        Info {
            title: title().to_string(),
            description: "Windows' registry as a panel: keys as folders, values as files"
                .to_string(),
            author: "after Registry Browser by Michael Yutsis".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    fn commands(&self) -> Vec<String> {
        vec![
            title().to_string(),
            msg!(ImportTitle, "Import a .reg file").to_string(),
        ]
    }

    fn run_command(&mut self, index: usize) -> Result<Option<String>, String> {
        if index == 0 {
            return Ok(Some(self.open(opening::NATIVE)));
        }
        left_alone(self.import())
            .map(|()| None)
            .map_err(|error| error.message)
    }

    fn prefixes(&self) -> Vec<String> {
        opening::PREFIXES.map(str::to_string).to_vec()
    }

    fn open_command(
        &mut self,
        prefix: &str,
        command: &str,
        _folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        let store = opening::store_of(prefix);
        let address = Address::parse(command, store).ok_or_else(|| no_key(command))?;
        self.open_at(address)
    }

    fn list(&mut self, instance: &str, path: &str) -> Result<Vec<FileEntry>, Error> {
        let place = placed(path)?;
        let store = self.store(instance);
        let entries = match &place {
            None => Ok(Store::roots()),
            Some(place) => store.list(place),
        };
        let entries = entries.map_err(|error| told(&error, path))?;
        let folder = match path {
            "" => "/".to_string(),
            path => path.to_string(),
        };
        self.panels
            .insert(instance.to_string(), Shown { store, folder });
        // The program opens a panel at its top; once it has read that, a synchro takes it on.
        if let Some((_, going)) = (self.starting).take_if(|(opened, _)| opened == instance) {
            self.going = Some(going);
            self.host.synchro().ask(0);
        }
        Ok(entries)
    }

    fn stat(&mut self, instance: &str, path: &str) -> Result<FileEntry, Error> {
        let (folder, name) = names::entry(path);
        let Some(place) = placed(folder)? else {
            // The top, or a root in it.
            placed(path)?;
            return Ok(FileEntry::folder(name));
        };
        (self.store(instance).stat(&place, name)).map_err(|error| told(&error, name))
    }

    fn read(
        &mut self,
        instance: &str,
        path: &str,
        offset: u64,
        buffer: &mut [u8],
    ) -> Result<usize, Error> {
        let (place, name) = entry_at(path)?;
        let screen = Screen(self.host);
        let work = Work::new(self.store(instance), &screen);
        let Target::Value(real) = work.target(&place, name)? else {
            return Err(told(&std::io::ErrorKind::NotFound.into(), name));
        };
        let value = (work.store.value(&place, &real)).map_err(|error| told(&error, name))?;
        let value = value.ok_or_else(|| told(&std::io::ErrorKind::NotFound.into(), name))?;
        let data = data::to_file(value.kind, &value.data);
        let start = usize::try_from(offset).map_or(data.len(), |at| at.min(data.len()));
        let count = buffer.len().min(data.len() - start);
        buffer[..count].copy_from_slice(&data[start..start + count]);
        Ok(count)
    }

    fn panel_title(&self, instance: &str, path: &str) -> String {
        let place = names::folder(path).ok().flatten();
        opening::panel_title(self.store(instance), place.as_ref())
    }

    fn panel_modes(&self, _instance: &str, _path: &str) -> Vec<Option<PanelMode>> {
        modes()
    }

    fn panel_info_lines(&self, instance: &str, path: &str) -> Vec<InfoLine> {
        let store = self.store(instance);
        let key = names::folder(path).ok().flatten();
        let key = key.map_or_else(String::new, |place| place.text());
        vec![
            InfoLine::new(msg!(InfoKey, "Key"), key),
            InfoLine::new(msg!(InfoView, "View"), opening::view_name(store)),
        ]
    }

    fn panel_flags(&self, _instance: &str) -> PanelFlags {
        PanelFlags {
            preserve_case: true,
            takes_paths: true,
            gives_files: true,
            deletes: true,
            makes_folders: true,
            ..PanelFlags::default()
        }
    }

    fn panel_keys(&self, instance: &str) -> Vec<PanelKey> {
        keys::panel_keys(self.store(instance))
    }

    fn panel_key(
        &mut self,
        instance: &str,
        path: &str,
        press: &KeyPress,
    ) -> Result<KeyAnswer, Error> {
        match left_alone(self.pressed(instance, path, press)) {
            // Some of it may be done: the panels show what is there now.
            Err(error) => {
                Screen(self.host).tell(&error.message);
                Ok(KeyAnswer {
                    reread_passive: true,
                    ..KeyAnswer::reread()
                })
            }
            answer => answer,
        }
    }

    fn panel_format(&self, _instance: &str, _path: &str) -> String {
        title().to_string()
    }

    fn put(&mut self, instance: &str, path: &str, request: &PutRequest) -> Result<(), Error> {
        let screen = Screen(self.host);
        let work = Work::new(self.store(instance), &screen);
        if request.mode.edit {
            for source in &request.sources {
                let edited = self.edited.get(source).ok_or_else(|| {
                    told(
                        &std::io::ErrorKind::NotFound.into(),
                        &source.display().to_string(),
                    )
                })?;
                work.put_back(edited, source)?;
            }
            return Ok(());
        }
        work.take(placed(path)?.as_ref(), &request.sources, request.moving)
    }

    fn get(&mut self, instance: &str, path: &str, request: &GetRequest) -> Result<(), Error> {
        let place = key_at(path)?;
        let screen = Screen(self.host);
        let work = Work::new(self.store(instance), &screen);
        if !request.mode.with_dialog() {
            let written = work.write_files(&place, &request.names, &request.destination)?;
            // The copies of editors long closed are gone from the disk.
            self.edited.retain(|path, _| path.exists());
            if request.mode.edit {
                let edited = written.into_iter();
                self.edited
                    .extend(edited.filter_map(|(path, edited)| Some((path, edited?))));
            }
            return Ok(());
        }
        let targets = work.targets(&place, &request.names)?;
        let keys = targets
            .iter()
            .any(|target| matches!(target, Target::Key(_)));
        let name = reg_name(&place, &request.names);
        match screen.copy_out(&request.destination, &name, keys, request.moving) {
            Some(out) => work.copy_out(&place, &request.names, &out, request.moving),
            None => Err(work::cancelled()),
        }
    }

    fn delete_files(
        &mut self,
        instance: &str,
        path: &str,
        names: &[String],
        mode: GetMode,
    ) -> Result<(), Error> {
        let place = key_at(path)?;
        let screen = Screen(self.host);
        Work::new(self.store(instance), &screen).delete(&place, names, mode.silent)
    }

    fn make_folder(
        &mut self,
        instance: &str,
        path: &str,
        name: &str,
        _mode: GetMode,
    ) -> Result<String, Error> {
        let place = key_at(path)?;
        let name = match name {
            "" => {
                let title = msg!(MakeTitle, "New key").text();
                let prompt = msg!(MakePrompt, "The key's name:").text();
                (self.host.input(title, prompt, "")).ok_or_else(work::cancelled)?
            }
            name => names::real(name),
        };
        let screen = Screen(self.host);
        Work::new(self.store(instance), &screen).make_key(&place, &name)?;
        // The cursor goes to the first key made of a path of them.
        Ok(names::shown(name.split('\\').next().unwrap_or(&name)))
    }

    fn close_panel(&mut self, instance: &str) {
        self.panels.remove(instance);
    }

    /// The panel goes where a command, a rename or a new value left it to go.
    fn synchro(&mut self, _param: u64) {
        let Some(going) = self.going.take() else {
            return;
        };
        let ours = |which: &&Which| {
            self.host.panel(**which).is_some_and(|state| {
                state.plugin.as_deref() == Some(PLUGIN) && state.folder == going.from
            })
        };
        let panel = [Which::Active, Which::Passive].iter().find(ours).copied();
        if let Some(which) = panel {
            (self.host).set_folder(which, &going.folder, going.cursor.as_deref());
        }
    }
}

export_plugin!(Registry);

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
