//! Torrent files as panels (U13c, after Artem Senichev's Torrent Info for FAR, its behaviour, no code;
//! ADR-0042): the files a `.torrent` names with their sizes under the torrent's name, and a text file of
//! what else it tells (the trackers, the info hash, the magnet link, the comment). Opened by Enter or
//! Ctrl+PgDn on a `*.torrent` and by the command line's `torrent:`. Read-only; only the info file has data
//! to view and copy. F3 on ".." shows it too, Alt+Shift+Ins puts the magnet link on the clipboard.

pub mod bencode;
pub mod telling;
pub mod torrent;
pub mod tree;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use nc_plugin_sdk::system::temp_file;
use nc_plugin_sdk::{
    Error, ErrorKind, FileEntry, Host, Info, InfoLine, KeyAnswer, KeyGo, KeyPress, OpenHow,
    PanelFlags, PanelKey, Plugin, export_plugin, msg,
};

use torrent::{Failure, Torrent};
use tree::{Entry, Kind, Tree};

/// The biggest file read as a torrent: one of a million files is far below it.
const MOST_BYTES: u64 = 256 << 20;

/// A torrent on a panel.
struct Opened {
    /// The `.torrent`'s own name.
    title: String,
    torrent: Torrent,
    tree: Tree,
    /// The info file's text.
    text: String,
}

/// The plugin.
pub struct TorrentInfo {
    host: Host,
    opened: HashMap<String, Opened>,
    count: u64,
}

fn failed(text: impl Into<String>) -> Error {
    Error::new(ErrorKind::Other, text.into())
}

/// The file's bytes, if a torrent may have so many.
fn bytes_of(path: &Path) -> Result<Vec<u8>, Error> {
    let told = |error: std::io::Error| failed(format!("{}: {error}", path.display()));
    let file = std::fs::File::open(path).map_err(told)?;
    let mut data = Vec::new();
    let read = file.take(MOST_BYTES + 1).read_to_end(&mut data);
    read.map_err(told)?;
    if u64::try_from(data.len()).is_ok_and(|length| length > MOST_BYTES) {
        let text = msg!(TooBig, "The file is too big for a torrent: {0}");
        return Err(failed(text.fill(&[&path.display()])));
    }
    Ok(data)
}

fn file_title(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

impl Opened {
    fn read(path: &Path) -> Result<Self, Error> {
        let data = bytes_of(path)?;
        let title = file_title(path);
        let torrent = torrent::parse(&data).map_err(|failure| match failure {
            Failure::Broken(at) => {
                let text = msg!(Broken, "Not a torrent file: {0} (at the byte {1})");
                failed(text.fill(&[&title, &at]))
            }
            Failure::NoTorrent => {
                let text = msg!(NoTorrent, "Not a torrent file: {0}");
                failed(text.fill(&[&title]))
            }
        })?;
        let text = telling::text(&torrent);
        let size = u64::try_from(text.len()).unwrap_or(u64::MAX);
        let tree = Tree::new(&torrent, msg!(InfoFile, "Torrent info.txt").text(), size);
        Ok(Self {
            title,
            torrent,
            tree,
            text,
        })
    }

    fn find(&self, path: &str) -> Result<&Entry, Error> {
        self.tree.find(path).ok_or_else(|| {
            let text = msg!(NotThere, "\"{0}\" is not in the torrent").fill(&[&path]);
            Error::new(ErrorKind::NotFound, text)
        })
    }

    /// The entry as the panel shows it: the info file as old as the torrent.
    fn dated(&self, mut entry: FileEntry, kind: Kind) -> FileEntry {
        let seconds = (self.torrent.created).and_then(|seconds| u64::try_from(seconds).ok());
        if kind == Kind::Info {
            entry.modified = seconds.and_then(|seconds| {
                SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
            });
        }
        entry
    }
}

/// A torrent's file viewed or copied: there is nothing of it here.
fn no_data(name: &str) -> Error {
    let text = msg!(
        NoData,
        "The torrent has only the name and the size of the file, not its data: {0}"
    );
    Error::new(ErrorKind::Unsupported, text.fill(&[&name]))
}

/// The file a command names, quoted or not, from the folder it was typed in.
fn named(command: &str, folder: Option<&Path>) -> Option<PathBuf> {
    let name = command.trim().trim_matches('"').trim();
    if name.is_empty() {
        return None;
    }
    Some(folder.map_or_else(|| name.into(), |folder| folder.join(name)))
}

impl TorrentInfo {
    fn open(&mut self, path: &Path) -> Result<KeyAnswer, Error> {
        let opened = Opened::read(path)?;
        self.count += 1;
        let instance = format!("torrent{}", self.count);
        self.opened.insert(instance.clone(), opened);
        Ok(KeyAnswer::go(KeyGo::Open(instance)))
    }

    fn at(&self, instance: &str) -> Result<&Opened, Error> {
        self.opened.get(instance).ok_or_else(|| {
            let text = msg!(NotOpen, "The torrent is not open");
            Error::new(ErrorKind::NotFound, text)
        })
    }

    /// The info file in the viewer.
    fn view(&self, opened: &Opened) -> Result<(), Error> {
        let told = |error: std::io::Error| failed(error.to_string());
        let (file, mut handle) = temp_file("nc-torrent", ".txt").map_err(told)?;
        let written = handle.write_all(opened.text.as_bytes());
        drop(handle);
        if written.is_err() || !self.host.view_titled(&file, &opened.title, true) {
            let _ = std::fs::remove_file(&file);
        }
        written.map_err(told)
    }
}

/// What is asked of a file with no data of its own: the first of the entries that is one.
fn dataless<'a>(opened: &Opened, path: &str, names: &'a [String]) -> Option<&'a String> {
    let is_one = |name: &&String| {
        let entry = opened.tree.find(&format!("{path}/{name}"));
        entry.is_some_and(|entry| entry.kind != Kind::Info)
    };
    names.iter().find(is_one)
}

impl Plugin for TorrentInfo {
    fn new(host: Host) -> Self {
        Self {
            host,
            opened: HashMap::new(),
            count: 0,
        }
    }

    fn info(&self) -> Info {
        Info {
            title: msg!(Title, "Torrent").to_string(),
            description:
                "Torrent files as panels: the files they name, the trackers, the info hash"
                    .to_string(),
            author: "after Torrent Info by Artem Senichev".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    fn prefixes(&self) -> Vec<String> {
        vec!["torrent".to_string()]
    }

    fn file_masks(&self) -> Vec<String> {
        vec!["*.torrent".to_string()]
    }

    fn open_command(
        &mut self,
        _prefix: &str,
        command: &str,
        folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        let path = named(command, folder);
        self.open(&path.ok_or_else(|| failed(msg!(Usage, "torrent:file").text()))?)
    }

    fn open_file(
        &mut self,
        path: &Path,
        how: OpenHow,
        _folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        match how {
            OpenHow::Enter | OpenHow::PgDn => self.open(path),
            // A search goes through what it can read.
            OpenHow::Search => Ok(self.open(path).unwrap_or_else(|_| KeyAnswer::pass())),
            _ => Ok(KeyAnswer::pass()),
        }
    }

    fn list(&mut self, instance: &str, path: &str) -> Result<Vec<FileEntry>, Error> {
        let opened = self.at(instance)?;
        let folder = opened.find(path)?;
        let dated = |entry: FileEntry| {
            let kind = (opened.tree.find(&format!("{path}/{}", entry.name)))
                .map_or(Kind::File, |entry| entry.kind);
            opened.dated(entry, kind)
        };
        Ok(opened.tree.list(folder).into_iter().map(dated).collect())
    }

    fn stat(&mut self, instance: &str, path: &str) -> Result<FileEntry, Error> {
        let opened = self.at(instance)?;
        let entry = opened.find(path)?;
        Ok(opened.dated(entry.listed(), entry.kind))
    }

    fn read(
        &mut self,
        instance: &str,
        path: &str,
        offset: u64,
        buffer: &mut [u8],
    ) -> Result<usize, Error> {
        let opened = self.at(instance)?;
        let entry = opened.find(path)?;
        if entry.kind != Kind::Info {
            return Err(no_data(&entry.name));
        }
        let data = opened.text.as_bytes();
        let start = usize::try_from(offset).map_or(data.len(), |at| at.min(data.len()));
        let count = buffer.len().min(data.len() - start);
        buffer[..count].copy_from_slice(&data[start..start + count]);
        Ok(count)
    }

    fn panel_title(&self, instance: &str, path: &str) -> String {
        let title = self.opened.get(instance).map(|opened| &opened.title);
        let path = path.trim_end_matches('/');
        title.map_or_else(String::new, |title| format!("torrent:{title}:{path}"))
    }

    fn panel_info_lines(&self, instance: &str, _path: &str) -> Vec<InfoLine> {
        let Some(Opened { torrent, .. }) = self.opened.get(instance) else {
            return Vec::new();
        };
        let hash = torrent.v1.as_ref().or(torrent.v2.as_ref());
        let trackers = torrent.trackers.iter().map(Vec::len).sum::<usize>();
        let created = torrent.created.and_then(telling::moment);
        vec![
            InfoLine::new(msg!(Name, "Name"), torrent.name.clone()),
            InfoLine::new(msg!(Size, "Size"), torrent.size().to_string()),
            InfoLine::new(msg!(Files, "Files"), torrent.files.len().to_string()),
            InfoLine::new(msg!(Trackers, "Trackers"), trackers.to_string()),
            InfoLine::new(msg!(Created, "Created"), created.unwrap_or_default()),
            InfoLine::new(msg!(Hash, "Info hash"), hash.cloned().unwrap_or_default()),
        ]
    }

    fn panel_flags(&self, _instance: &str) -> PanelFlags {
        PanelFlags {
            preserve_case: true,
            ..PanelFlags::default()
        }
    }

    fn panel_keys(&self, _instance: &str) -> Vec<PanelKey> {
        ["F3", "F4", "F5", "F6", "Alt+Shift+Ins"]
            .map(|key| PanelKey::new(key, ""))
            .to_vec()
    }

    fn panel_key(
        &mut self,
        instance: &str,
        path: &str,
        press: &KeyPress,
    ) -> Result<KeyAnswer, Error> {
        let opened = self.at(instance)?;
        let names = match press.key.as_str() {
            "Alt+Shift+Ins" => {
                self.host.set_clipboard(&telling::magnet(&opened.torrent));
                return Ok(KeyAnswer::default());
            }
            "F3" if press.current.is_none() => {
                self.view(opened)?;
                return Ok(KeyAnswer::default());
            }
            "F3" | "F4" => press.current.iter().cloned().collect(),
            _ => press.targets(),
        };
        // A folder's F3 is the program's (its size), a copy of one has only files without data.
        let folder = |name: &String| {
            let entry = opened.tree.find(&format!("{path}/{name}"));
            entry.is_some_and(|entry| entry.kind == Kind::Folder)
        };
        if matches!(press.key.as_str(), "F3" | "F4") && names.iter().any(folder) {
            return Ok(KeyAnswer::pass());
        }
        match dataless(opened, path, &names) {
            Some(name) => Err(no_data(name)),
            None => Ok(KeyAnswer::pass()),
        }
    }

    fn panel_format(&self, _instance: &str, _path: &str) -> String {
        "torrent".to_string()
    }

    fn close_panel(&mut self, instance: &str) {
        self.opened.remove(instance);
    }
}

export_plugin!(TorrentInfo);

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
