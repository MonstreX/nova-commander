//! A table's memo file as LookDBF reads it (`OpenMemo`, `GetMemo`, `ParseMemoExt`, `db_use.cpp`):
//! dBase III's `.dbt` (512-byte blocks, a text up to 0x1A), dBase IV's `.dbt` (its block size in its
//! header, each text with an 8-byte head of its length) and FoxPro's `.fpt` (its block size and each
//! text's head big-endian). The memo's name: the table's with the extension of the user's pairs
//! (`DBC:DCT,FRX:FRT`, `:EXT` for a table without one, `EXT:` for a memo without one), else `.fpt` /
//! `.dbt`.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// LookDBF's memo extension pairs by default (`DefMemExt`).
pub const DEFAULT_PAIRS: &str = "DBC:DCT,FRX:FRT,SCX:SCT,MNX:MNT,VCX:VCT,PJX:PJT";

/// A memo file's layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoKind {
    Dbase3,
    Dbase4,
    Fox,
}

/// The memo layout of a table of kind `kind` (the header's first byte), none for a table without one.
pub fn kind_of(kind: u8) -> Option<MemoKind> {
    match kind {
        0x83 => Some(MemoKind::Dbase3),
        0x8B => Some(MemoKind::Dbase4),
        0xF5 | 0x30 | 0x31 | 0x32 | 0xFB | 0x43 => Some(MemoKind::Fox),
        _ => None,
    }
}

/// The memo file of the table `table` by the extension `pairs`.
pub fn memo_path(table: &Path, kind: MemoKind, pairs: &str) -> PathBuf {
    let extension = table.extension().map(|e| e.to_string_lossy().into_owned());
    let lower = extension
        .as_deref()
        .is_some_and(|e| e.chars().any(char::is_lowercase));
    for pair in pairs.split(',') {
        let Some((from, to)) = pair.split_once(':') else {
            continue;
        };
        let (from, to) = (from.trim(), to.trim());
        let same = match &extension {
            Some(extension) => from.eq_ignore_ascii_case(extension),
            None => from.is_empty(),
        };
        if same {
            return if to.is_empty() {
                table.with_extension("")
            } else {
                table.with_extension(to)
            };
        }
    }
    let own = match kind {
        MemoKind::Fox => "FPT",
        MemoKind::Dbase3 | MemoKind::Dbase4 => "DBT",
    };
    table.with_extension(if lower {
        own.to_lowercase()
    } else {
        own.to_string()
    })
}

/// The memo `path` itself, else its extension in the other case (a system whose names have case).
fn open_either(path: &Path) -> io::Result<File> {
    File::open(path).or_else(|error| {
        let extension = path.extension().map(|e| e.to_string_lossy().into_owned());
        let other = extension.map(|extension| {
            if extension.chars().any(char::is_lowercase) {
                extension.to_uppercase()
            } else {
                extension.to_lowercase()
            }
        });
        match other {
            Some(other) => File::open(path.with_extension(other)).map_err(|_| error),
            None => Err(error),
        }
    })
}

/// An open memo file.
#[derive(Debug)]
pub struct Memo {
    file: File,
    kind: MemoKind,
    block: u64,
    len: u64,
}

impl Memo {
    /// The memo at `path` of the layout `kind`.
    pub fn open(path: &Path, kind: MemoKind) -> io::Result<Self> {
        let mut file = open_either(path)?;
        let mut head = [0u8; 512];
        file.read_exact(&mut head)?;
        let block = match kind {
            MemoKind::Dbase3 => 512,
            MemoKind::Dbase4 => u64::from(u16::from_le_bytes([head[20], head[21]])),
            MemoKind::Fox => u64::from(u16::from_be_bytes([head[6], head[7]])),
        };
        if block == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Not a memo file",
            ));
        }
        let len = file.metadata()?.len();
        Ok(Self {
            file,
            kind,
            block,
            len,
        })
    }

    /// The text of block `number` (0: none, an empty text); its bytes as stored.
    pub fn read(&mut self, number: u64) -> io::Result<Vec<u8>> {
        if number == 0 {
            return Ok(Vec::new());
        }
        let at = number
            .checked_mul(self.block)
            .filter(|&at| at < self.len)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "No such memo block"))?;
        self.file.seek(SeekFrom::Start(at))?;
        let room = self.len - at;
        match self.kind {
            MemoKind::Dbase3 => {
                let mut text = Vec::new();
                (&mut self.file).take(room).read_to_end(&mut text)?;
                let end = text.iter().position(|&b| b == 0x1A).unwrap_or(text.len());
                text.truncate(end);
                Ok(text)
            }
            MemoKind::Dbase4 | MemoKind::Fox => {
                let mut head = [0u8; 8];
                self.file.read_exact(&mut head)?;
                let length = if self.kind == MemoKind::Fox {
                    u64::from(u32::from_be_bytes([head[4], head[5], head[6], head[7]]))
                } else {
                    if head[..4] != [0xFF, 0xFF, 0x08, 0x00] {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Not a memo block",
                        ));
                    }
                    u64::from(u32::from_le_bytes([head[4], head[5], head[6], head[7]]))
                        .saturating_sub(8)
                };
                let mut text = Vec::new();
                (&mut self.file)
                    .take(length.min(room - 8))
                    .read_to_end(&mut text)?;
                Ok(text)
            }
        }
    }
}

/// A memo field's block number: binary in a field under 10 bytes (4 bytes, 8 from 8 on), digits in
/// dBase's 10.
pub fn block_of(bytes: &[u8]) -> u64 {
    if bytes.len() < 10 {
        let number = match bytes.len() {
            0..4 => 0,
            4..8 => i64::from(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
            _ => i64::from_le_bytes(bytes[..8].try_into().unwrap_or([0; 8])),
        };
        u64::try_from(number).unwrap_or(0)
    } else {
        u64::try_from(crate::numbers::field_scaled(bytes, 0)).unwrap_or(0)
    }
}

#[cfg(test)]
#[path = "memo_tests.rs"]
mod tests;
