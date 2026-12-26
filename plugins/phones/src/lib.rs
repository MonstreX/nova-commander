//! Android phones over USB on a panel (U14, ADR-0043; far2l's MTP and ADB plugins the measure, their
//! behaviour, no code): the top lists the phones connected, a phone its storages, a storage its folders
//! and files. Opened from the drive menu, F11 and the command line's `phone:`; with one phone and one
//! storage it opens at the storage. Copies go through the program's dialog and engine (ADR-0037).

mod adb;
mod holder;
mod line;
mod mtp;
mod names;
mod phone;
mod phones;
mod scratch;
#[cfg(feature = "virtual-phone")]
mod virtual_phone;
mod waiting;
mod writing;

use std::path::Path;

use nc_plugin_sdk::{
    Coming, Error, ErrorKind, FileEntry, Host, Info, InfoLine, InputOptions, KeyAnswer, KeyGo,
    KeyPress, PanelFlags, PanelKey, PanelMode, Plugin, Times, Which, WriteMode, export_plugin, msg,
};

use phone::{Fault, Item};
use phones::{Found, Phones};
use writing::Writing;

/// The plugin's name as the program's panels report it.
const PLUGIN: &str = "phones";
/// The one panel there is (ADR-0043 §1): two panels on it show one set of phones, so a file moves
/// within a phone and a place in the history is found again.
const INSTANCE: &str = "usb";
const RENAME: &str = "Shift+F6";
/// The command line's prefix.
const PREFIX: &str = "phone";

fn title() -> &'static str {
    msg!(Title, "Phones").text()
}

/// Where a panel goes once the program is at it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Going {
    /// The folder the panel is at now.
    from: String,
    folder: String,
    cursor: Option<String>,
}

/// The plugin.
pub struct PhonesPlugin {
    host: Host,
    phones: Phones,
    writing: Writing,
    /// No panel shows the phones any more; a file goes on being written.
    closed: bool,
    /// The folder a panel just opened goes to once its top is listed.
    starting: Option<String>,
    going: Option<Going>,
}

/// The modes of the panel's top and of a phone's: the names and what is told beside them.
fn name_and_note() -> Vec<Option<PanelMode>> {
    let mode = PanelMode {
        columns: "N,Z".to_string(),
        widths: "0,27".to_string(),
        titles: vec![
            Some(msg!(ColumnName, "Name").to_string()),
            Some(msg!(ColumnAbout, "About").to_string()),
        ],
        ..PanelMode::default()
    };
    vec![Some(mode); 10]
}

/// The phones of both ways: one with USB debugging on is there by MTP and by ADB.
fn connected() -> Result<Vec<Found>, Fault> {
    let debugged = adb::connected();
    match mtp::connected() {
        Ok(mut found) => {
            found.extend(debugged);
            Ok(found)
        }
        Err(_) if !debugged.is_empty() => Ok(debugged),
        Err(fault) => Err(fault),
    }
}

fn phone_entry(found: &Found) -> FileEntry {
    FileEntry {
        description: found.note.clone(),
        ..FileEntry::folder(&found.name)
    }
}

impl PhonesPlugin {
    /// The panel opened: at `folder`, or at the one storage of the one phone there is.
    fn open(&mut self, folder: Option<String>) -> Result<String, Error> {
        self.starting = match folder {
            Some(folder) => {
                self.stat(INSTANCE, &folder)?;
                Some(folder)
            }
            None => self.only_storage()?,
        };
        Ok(INSTANCE.to_string())
    }

    /// The connections closed once no panel shows the phones and no file goes to one.
    fn let_go_once_done(&mut self) {
        if self.closed && !self.writing.is_going() {
            self.phones.let_go();
        }
    }

    fn go(&mut self, going: Going) {
        self.going = Some(going);
        self.host.synchro().ask(0);
    }

    /// Shift+F6: another name for the entry under the cursor, in its folder (the program's own F6 goes
    /// to the other panel).
    fn ask_name(&mut self, path: &str, name: &str) -> Result<KeyAnswer, Error> {
        let title = msg!(RenameTitle, "Rename").text();
        let prompt = msg!(RenameTo, "Rename \"{0}\" to:").fill(&[&name]);
        let options = InputOptions {
            no_ampersand: true,
            ..InputOptions::default()
        };
        let typed = self.host.input_with(title, &prompt, name, options);
        let Some(new) = typed.filter(|new| new != name) else {
            return Ok(KeyAnswer::default());
        };
        if new.contains('/') || new.trim().is_empty() {
            let text = msg!(BadName, "It cannot be a name: {0}").fill(&[&new]);
            return Err(Error::new(ErrorKind::Other, text));
        }
        let (from, to) = (names::join(path, name), names::join(path, &new));
        self.rename(INSTANCE, &from, &to, false)?;
        self.go(Going {
            from: path.to_string(),
            folder: path.to_string(),
            cursor: Some(new),
        });
        Ok(KeyAnswer {
            reread_passive: true,
            ..KeyAnswer::default()
        })
    }

    fn only_storage(&mut self) -> Result<Option<String>, Error> {
        let name = match self.phones.look()? {
            [] => {
                let text = msg!(
                    NoPhone,
                    "No phone is connected. Plug it in, unlock its screen and choose \"File transfer\" in its USB notification."
                );
                return Err(Error::new(ErrorKind::NotFound, text.text()));
            }
            [found] => found.name.clone(),
            _ => return Ok(None),
        };
        let phone = names::join("/", &name);
        let host = self.host;
        let storages = self.phones.list(&phone, &|| host.cancelled())?;
        Ok(Some(match storages.as_slice() {
            [storage] => names::join(&phone, &storage.name),
            _ => phone,
        }))
    }
}

impl Plugin for PhonesPlugin {
    fn new(host: Host) -> Self {
        Self {
            host,
            phones: Phones::new(connected, move |found, stopped| {
                holder::free(host, found, stopped)
            }),
            writing: Writing::default(),
            closed: false,
            starting: None,
            going: None,
        }
    }

    fn info(&self) -> Info {
        Info {
            title: title().to_string(),
            description: "Android phones connected by USB: their storages as panels".to_string(),
            author: "after far2l's MTP and ADB plugins".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    fn commands(&self) -> Vec<String> {
        vec![title().to_string()]
    }

    fn run_command(&mut self, _index: usize) -> Result<Option<String>, String> {
        self.open(None).map(Some).map_err(|error| error.message)
    }

    fn disks(&self) -> Vec<String> {
        vec![title().to_string()]
    }

    fn open_disk(&mut self, _index: usize) -> Result<Option<String>, String> {
        self.run_command(0)
    }

    fn prefixes(&self) -> Vec<String> {
        vec![PREFIX.to_string()]
    }

    fn open_command(
        &mut self,
        _prefix: &str,
        command: &str,
        _folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        let path = command.trim().trim_matches('"').trim_matches('/');
        let folder = (!path.is_empty()).then(|| names::join("/", path));
        Ok(KeyAnswer::go(KeyGo::Open(self.open(folder)?)))
    }

    fn list(&mut self, _instance: &str, path: &str) -> Result<Vec<FileEntry>, Error> {
        self.closed = false;
        if names::first(path).is_some() {
            let host = self.host;
            let items = self.phones.list(path, &|| host.cancelled())?;
            return Ok(items.iter().map(Item::entry).collect());
        }
        let entries = self.phones.look()?.iter().map(phone_entry).collect();
        // The program opens a panel at its top; once it has read that, a synchro takes it on.
        if let Some(folder) = self.starting.take() {
            self.go(Going {
                from: "/".to_string(),
                folder,
                cursor: None,
            });
        }
        Ok(entries)
    }

    fn stat(&mut self, _instance: &str, path: &str) -> Result<FileEntry, Error> {
        match names::first(path) {
            None => Ok(FileEntry::folder("")),
            Some((name, "/")) => {
                let shown = self.phones.look()?.iter().find(|found| found.name == name);
                shown.map(phone_entry).ok_or_else(|| {
                    let text = msg!(NotConnected, "The phone is not connected: {0}");
                    Error::new(ErrorKind::NotFound, text.fill(&[&name]))
                })
            }
            Some(_) => {
                let host = self.host;
                let item = (self.phones).ask(path, &|| host.cancelled(), |phone, path, stop| {
                    phone.stat(path, stop)
                })?;
                Ok(item.entry())
            }
        }
    }

    fn read(
        &mut self,
        _instance: &str,
        path: &str,
        offset: u64,
        buffer: &mut [u8],
    ) -> Result<usize, Error> {
        let host = self.host;
        let length = buffer.len();
        let data = (self.phones).ask(path, &|| host.cancelled(), move |phone, path, stop| {
            phone.read(path, offset, length, stop)
        })?;
        let count = data.len().min(length);
        buffer[..count].copy_from_slice(&data[..count]);
        Ok(count)
    }

    fn panel_title(&self, _instance: &str, path: &str) -> String {
        format!("{PREFIX}:{}", path.trim_matches('/'))
    }

    fn panel_format(&self, _instance: &str, _path: &str) -> String {
        title().to_string()
    }

    fn panel_modes(&self, _instance: &str, path: &str) -> Vec<Option<PanelMode>> {
        match names::first(path) {
            None | Some((_, "/")) => name_and_note(),
            Some(_) => Vec::new(),
        }
    }

    fn panel_info_lines(&self, _instance: &str, path: &str) -> Vec<InfoLine> {
        let Some((found, told)) = self.phones.told(path) else {
            return Vec::new();
        };
        let facts = &told.facts;
        let mut lines = vec![
            InfoLine::new(msg!(InfoMaker, "Maker"), facts.maker.clone()),
            InfoLine::new(msg!(InfoModel, "Model"), facts.model.clone()),
            InfoLine::new(msg!(InfoVersion, "Version"), facts.version.clone()),
            InfoLine::new(msg!(InfoSerial, "Serial number"), facts.serial.clone()),
            InfoLine::new(msg!(InfoWay, "Connection"), found.note.clone()),
        ];
        let storages = told.storages.iter();
        lines.extend(storages.map(|storage| InfoLine::new(&storage.name, storage.note.clone())));
        lines
    }

    /// In a storage, its free space (FAR's `FreeSize`).
    fn panel_free_size(&self, _instance: &str, path: &str) -> Option<u64> {
        self.phones.free_space(path)
    }

    fn panel_flags(&self, _instance: &str) -> PanelFlags {
        PanelFlags {
            preserve_case: true,
            program_copies: true,
            ..PanelFlags::default()
        }
    }

    fn panel_keys(&self, _instance: &str) -> Vec<PanelKey> {
        vec![PanelKey::new(RENAME, msg!(RenameKey, "Rename").text())]
    }

    fn panel_key(
        &mut self,
        _instance: &str,
        path: &str,
        press: &KeyPress,
    ) -> Result<KeyAnswer, Error> {
        match (names::first(path), &press.current) {
            // A phone and its storages have the names they have.
            (Some((_, inside)), Some(name)) if inside != "/" && press.key == RENAME => {
                self.ask_name(path, name)
            }
            _ => Ok(KeyAnswer::default()),
        }
    }

    fn close_panel(&mut self, _instance: &str) {
        self.closed = true;
        self.let_go_once_done();
    }

    fn coming(&mut self, _instance: &str, path: &str, coming: &Coming) -> Result<(), Error> {
        self.writing.told_of(path, coming);
        Ok(())
    }

    fn write(
        &mut self,
        _instance: &str,
        path: &str,
        mode: WriteMode,
        data: &[u8],
    ) -> Result<(), Error> {
        let host = self.host;
        let stopped = || host.cancelled();
        match mode {
            WriteMode::New => (self.writing).begin(&mut self.phones, path, data, &stopped),
            WriteMode::Append => (self.writing).add(&mut self.phones, path, data, &stopped),
        }
    }

    fn write_end(&mut self, _instance: &str, path: &str) -> Result<(), Error> {
        let host = self.host;
        let ended = (self.writing).end(&mut self.phones, path, &|| host.cancelled());
        self.phones.room_changed(path);
        self.let_go_once_done();
        ended
    }

    fn write_abort(&mut self, _instance: &str, path: &str) -> Result<(), Error> {
        let dropped = self.writing.drop_file(&mut self.phones, path);
        self.let_go_once_done();
        dropped
    }

    fn make_dir(&mut self, _instance: &str, path: &str) -> Result<(), Error> {
        let host = self.host;
        (self.phones).ask(path, &|| host.cancelled(), |phone, path, stop| {
            phone.make_folder(path, stop)
        })
    }

    fn rename(
        &mut self,
        _instance: &str,
        from: &str,
        to: &str,
        replace: bool,
    ) -> Result<(), Error> {
        let name = names::entry(from).1;
        let Some((_, inside)) = names::first(to).filter(|_| Phones::same_phone(from, to)) else {
            // The phone's other way may show the very file: replaced, then deleted as the source, it would
            // be lost.
            let fault = match replace && self.phones.one_device(from, to) {
                true => Fault::Itself,
                false => Fault::Unsupported,
            };
            return Err(fault.told(name));
        };
        let (host, target) = (self.host, inside.to_string());
        (self.phones).ask(from, &|| host.cancelled(), move |phone, from, stop| {
            phone.rename(from, &target, replace, stop)
        })?;
        self.writing.renamed(from, to);
        Ok(())
    }

    fn remove(&mut self, _instance: &str, path: &str, folder: bool) -> Result<(), Error> {
        let host = self.host;
        self.phones.room_changed(path);
        (self.phones).ask(path, &|| host.cancelled(), move |phone, path, stop| {
            phone.remove(path, folder, stop)
        })
    }

    /// A phone takes a file's date only as the file is made: what it was given then is there.
    fn set_times(&mut self, _instance: &str, path: &str, times: &Times) -> Result<(), Error> {
        match self.writing.has_times(path, times) {
            true => Ok(()),
            false => Err(Fault::Unsupported.told(names::entry(path).1)),
        }
    }

    /// The panel goes where it was opened for, or onto what was renamed.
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

export_plugin!(PhonesPlugin);
