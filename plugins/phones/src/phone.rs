//! What a phone is to the panel, however it is reached (ADR-0043): its folders and files by their paths
//! (`/<storage>/<folder>/<file>`), and what may go wrong with it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use nc_plugin_sdk::{Error, ErrorKind, FileEntry, msg};

/// A folder, a file or a storage of a phone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub folder: bool,
    /// It leads to what is shown (ADB only): deleted by itself, not with what it leads to.
    pub link: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    /// What is worth telling beside the name (a storage's free space).
    pub note: String,
    /// A storage's free space in bytes, as the phone tells it; `None`: not told.
    pub free: Option<u64>,
}

impl Item {
    pub fn folder(name: &str) -> Self {
        Self {
            name: name.to_string(),
            folder: true,
            ..Self::default()
        }
    }

    /// As the panel shows it: a name with a dot first is hidden, as on any Linux.
    pub fn entry(&self) -> FileEntry {
        // Windows' bits, as the program takes a link from a plugin on any system.
        let bits = [(self.link, 0x400), (self.folder, 0x10)];
        let bits = bits.iter().filter(|(on, _)| *on && self.link);
        FileEntry {
            attributes: bits.map(|(_, bit)| bit).sum(),
            name: self.name.clone(),
            is_dir: self.folder,
            size: self.size,
            modified: self.modified,
            created: self.created,
            hidden: self.name.starts_with('.'),
            description: self.note.clone(),
            ..FileEntry::default()
        }
    }
}

/// `bytes` as a person reads it: "118.2 GB".
pub fn size_text(bytes: u64) -> String {
    let mut unit = 1u64 << 10;
    let mut units = ["KB", "MB", "GB", "TB"].into_iter().peekable();
    while let Some(name) = units.next() {
        if bytes < unit << 10 || units.peek().is_none() {
            let tenths = u128::from(bytes) * 10 / u128::from(unit);
            return format!("{}.{} {name}", tenths / 10, tenths % 10);
        }
        unit <<= 10;
    }
    String::new()
}

/// A storage's free room, as its note tells it.
pub fn free_of(free: u64, whole: u64) -> String {
    msg!(FreeOf, "{0} free of {1}").fill(&[&size_text(free), &size_text(whole)])
}

/// What went wrong with a phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    NotFound,
    Denied,
    Exists,
    Unsupported,
    Cancelled,
    /// The phone is at something else.
    Busy,
    /// It answers but shows no storage: locked, or its USB mode is another.
    Locked,
    /// The cable is out, or the phone let the connection go.
    Gone,
    /// Another program has it.
    Held,
    /// The program of this name holds it.
    HeldBy(String),
    /// The system lets no plain user at it (Linux's USB rights).
    NoRights,
    /// It does not let this computer debug it (ADB).
    Untrusted,
    Full,
    /// A folder to be deleted has something in it.
    NotEmpty,
    /// The file sent is not as long as it was told to be.
    Changed,
    /// What is to be replaced is, or may be, the very file that is moved there.
    Itself,
    Other(String),
}

impl Fault {
    /// Whether the connection is of no use any more: the next request opens it anew.
    pub fn ends_connection(&self) -> bool {
        matches!(self, Self::Gone)
    }

    /// The phone does not say what the entry is.
    pub fn not_told() -> Self {
        Self::Other(msg!(NoDetails, "the phone tells nothing of it").to_string())
    }

    /// What the user reads, about `name`.
    pub fn told(&self, name: &str) -> Error {
        Error::new(self.kind(), self.text(name))
    }

    /// The kind of error the program is told.
    fn kind(&self) -> ErrorKind {
        match self {
            Self::NotFound => ErrorKind::NotFound,
            Self::Denied | Self::NoRights | Self::Untrusted => ErrorKind::Denied,
            Self::Exists => ErrorKind::Exists,
            Self::Unsupported => ErrorKind::Unsupported,
            Self::Cancelled => ErrorKind::Cancelled,
            _ => ErrorKind::Other,
        }
    }

    /// The words about `name`: what is wrong with it, or with the phone.
    fn text(&self, name: &str) -> String {
        match self {
            Self::NotFound => msg!(NotThere, "It is not on the phone: {0}").fill(&[&name]),
            Self::Denied => msg!(Denied, "The phone does not allow it: {0}").fill(&[&name]),
            Self::Exists => msg!(Exists, "It is on the phone already: {0}").fill(&[&name]),
            Self::Unsupported => msg!(Unsupported, "The phone cannot do it: {0}").fill(&[&name]),
            Self::Full => msg!(Full, "There is no room on the phone: {0}").fill(&[&name]),
            Self::NotEmpty => msg!(NotEmpty, "The folder is not empty: {0}").fill(&[&name]),
            Self::Changed => msg!(
                Changed,
                "The file changed its size while it was copied: {0}"
            )
            .fill(&[&name]),
            Self::Itself => msg!(
                Itself,
                "It may be the same file, shown in two ways: {0}. Moved onto itself, it would be lost."
            )
            .fill(&[&name]),
            Self::Other(text) => format!("{name}: {text}"),
            Self::Cancelled
            | Self::Busy
            | Self::Locked
            | Self::Gone
            | Self::Held
            | Self::HeldBy(_)
            | Self::NoRights
            | Self::Untrusted => self.phone_text(),
        }
    }

    /// What is wrong with the phone or its connection, no name in it.
    fn phone_text(&self) -> String {
        match self {
            Self::Cancelled => msg!(Cancelled, "Cancelled").to_string(),
            Self::Busy => msg!(
                Busy,
                "The phone is busy with another file. Try again once it is copied."
            )
            .to_string(),
            Self::Locked => msg!(
                Locked,
                "The phone shows no storage. Unlock its screen and choose \"File transfer\" in its USB notification."
            )
            .to_string(),
            Self::Gone => msg!(
                Gone,
                "The connection with the phone is lost. Check the cable and try again."
            )
            .to_string(),
            Self::Held => msg!(
                Held,
                "Another program holds the phone. Close it (the desktop's window of the phone, a photo program) and try again."
            )
            .to_string(),
            Self::HeldBy(holder) => msg!(
                HeldBy,
                "The program {0} holds the phone. Close it and try again."
            )
            .fill(&[&holder]),
            Self::NoRights => msg!(
                NoRights,
                "The system does not let you use the phone's USB connection. Your distribution's package with libmtp's udev rules (libmtp-common, libmtp) gives the right; plug the phone in again after it."
            )
            .to_string(),
            Self::Untrusted => msg!(
                Untrusted,
                "Allow USB debugging in the question on the phone's screen and try again."
            )
            .to_string(),
            // About a name: `text`'s.
            Self::NotFound
            | Self::Denied
            | Self::Exists
            | Self::Unsupported
            | Self::Full
            | Self::NotEmpty
            | Self::Changed
            | Self::Itself
            | Self::Other(_) => self.text(""),
        }
    }
}

/// The user's Esc, as the phone's thread sees it.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// `Cancelled` once the user has stopped it.
    pub fn check(&self) -> Result<(), Fault> {
        match self.0.load(Ordering::Relaxed) {
            true => Err(Fault::Cancelled),
            false => Ok(()),
        }
    }
}

/// The writing half of a phone played by a test that writes nothing.
#[cfg(test)]
macro_rules! read_only {
    () => {
        fn make(
            &mut self,
            _: &str,
            _: u64,
            _: Option<std::time::SystemTime>,
            _: &Stop,
        ) -> Result<(), Fault> {
            Err(Fault::Unsupported)
        }
        fn append(&mut self, _: &str, _: Vec<u8>) -> Result<(), Fault> {
            Err(Fault::Unsupported)
        }
        fn finish(&mut self, _: &str) -> Result<(), Fault> {
            Err(Fault::Unsupported)
        }
        fn abort(&mut self, _: &str) {}
        fn make_folder(&mut self, _: &str, _: &Stop) -> Result<(), Fault> {
            Err(Fault::Unsupported)
        }
        fn rename(&mut self, _: &str, _: &str, _: bool, _: &Stop) -> Result<(), Fault> {
            Err(Fault::Unsupported)
        }
        fn remove(&mut self, _: &str, _: bool, _: &Stop) -> Result<(), Fault> {
            Err(Fault::Unsupported)
        }
    };
}

#[cfg(test)]
pub(crate) use read_only;

/// What a phone tells of itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub maker: String,
    pub model: String,
    pub version: String,
    pub serial: String,
}

/// One connected phone. All its calls come from its own thread (`line`), one at a time.
pub trait Phone {
    fn facts(&self) -> Facts;

    /// The folder `path` as it is now (`/`: the storages).
    fn list(&mut self, path: &str, stop: &Stop) -> Result<Vec<Item>, Fault>;

    /// One item, as the folder told of it last.
    fn stat(&mut self, path: &str, stop: &Stop) -> Result<Item, Fault>;

    /// `length` bytes of the file from `offset`; fewer only at its end, none past it.
    fn read(
        &mut self,
        path: &str,
        offset: u64,
        length: usize,
        stop: &Stop,
    ) -> Result<Vec<u8>, Fault>;

    /// The new file `path` begun: it will have `size` bytes and the date `modified` (none: now's).
    /// `Busy` while the phone takes another.
    fn make(
        &mut self,
        path: &str,
        size: u64,
        modified: Option<SystemTime>,
        stop: &Stop,
    ) -> Result<(), Fault>;

    /// The next bytes of a file begun. After a fault nothing of it is on the phone.
    fn append(&mut self, path: &str, data: Vec<u8>) -> Result<(), Fault>;

    /// All the bytes of a file begun are there.
    fn finish(&mut self, path: &str) -> Result<(), Fault>;

    /// A file begun is given up: nothing of it stays on the phone.
    fn abort(&mut self, path: &str);

    fn make_folder(&mut self, path: &str, stop: &Stop) -> Result<(), Fault>;

    /// `from` is to be `to`; `Unsupported` for what is copied and deleted instead.
    fn rename(&mut self, from: &str, to: &str, replace: bool, stop: &Stop) -> Result<(), Fault>;

    /// A file, or an empty folder, deleted.
    fn remove(&mut self, path: &str, folder: bool, stop: &Stop) -> Result<(), Fault>;
}
