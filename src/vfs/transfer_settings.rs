//! A copy's transfer settings for a provider's side (ADR-0037, API 16's `NcTransferSettings`; WinSCP's
//! `TCopyParamType` as far as a copy uses it): kept and shown by the plugin, carried by the copy dialog,
//! applied by the engine.

/// The case of the names a copy writes (WinSCP's `TFileNameCase`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NameCase {
    #[default]
    Keep,
    Upper,
    Lower,
    FirstUpper,
    /// An upper-case 8.3 name lowered, the others as they are.
    LowerShort,
}

/// Which files go as text, their lines' ends changed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TextMode {
    #[default]
    Off,
    All,
    /// The files of these masks (the program's masks).
    Masks(String),
}

/// Which files go under `<name>.filepart` first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Resume {
    #[default]
    Off,
    On,
    /// The files of this many bytes or more.
    From(u64),
}

/// A copy's transfer settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferSettings {
    /// The copy keeps its source's modification time.
    pub keep_time: bool,
    /// A download's characters a disk refuses written as `%XX`, an upload's `%XX` read back.
    pub replace_invalid: bool,
    /// The Unix rights an upload's files get; `None`: the server's.
    pub rights: Option<u16>,
    /// With `rights`: a folder gets X where it has R.
    pub add_x: bool,
    /// Rights or times the server refuses are let be.
    pub ignore_rights_errors: bool,
    /// A download of a file its owner cannot write comes read-only.
    pub keep_read_only: bool,
    /// An upload's source loses its Archive attribute.
    pub clear_archive: bool,
    pub name_case: NameCase,
    pub text: TextMode,
    /// Bytes a second; 0: no limit.
    pub speed_limit: u64,
    pub resume: Resume,
    /// The plugin's line of them for the copy dialog (NetBox's `GetInfoStr`).
    pub summary: String,
}

impl Default for TransferSettings {
    /// The ABI's `NcTransferSettings::DEFAULT`: names as they are, binary, times kept, no limit.
    fn default() -> Self {
        Self {
            keep_time: true,
            replace_invalid: false,
            rights: None,
            add_x: false,
            ignore_rights_errors: false,
            keep_read_only: false,
            clear_archive: false,
            name_case: NameCase::Keep,
            text: TextMode::Off,
            speed_limit: 0,
            resume: Resume::Off,
            summary: String::new(),
        }
    }
}
