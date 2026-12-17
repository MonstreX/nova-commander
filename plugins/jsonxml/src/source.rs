//! Where a document's bytes are: its file, read where a node is when it is shown or written out (a big
//! document is never held whole), or the clipboard's text kept in memory.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    File(PathBuf),
    Memory(Vec<u8>),
}

impl Source {
    /// The bytes from its start, to be parsed.
    pub fn reader(&self) -> io::Result<Box<dyn io::BufRead + '_>> {
        match self {
            Self::File(path) => Ok(Box::new(io::BufReader::with_capacity(
                1 << 16,
                File::open(path)?,
            ))),
            Self::Memory(data) => Ok(Box::new(data.as_slice())),
        }
    }

    /// Its length in bytes.
    pub fn size(&self) -> u64 {
        match self {
            Self::File(path) => std::fs::metadata(path).map_or(0, |data| data.len()),
            Self::Memory(data) => u64::try_from(data.len()).unwrap_or(u64::MAX),
        }
    }

    /// Opened to read pieces of it.
    pub fn open(&self) -> io::Result<Opened<'_>> {
        let file = match self {
            Self::File(path) => Some(File::open(path)?),
            Self::Memory(_) => None,
        };
        Ok(Opened { source: self, file })
    }
}

/// A source opened once for many pieces.
pub struct Opened<'a> {
    source: &'a Source,
    file: Option<File>,
}

impl Opened<'_> {
    /// Up to `len` bytes from `start` (fewer at its end).
    pub fn bytes(&mut self, start: u64, len: u64) -> io::Result<Vec<u8>> {
        match (&mut self.file, self.source) {
            (Some(file), _) => {
                file.seek(SeekFrom::Start(start))?;
                let mut out = Vec::new();
                file.by_ref().take(len).read_to_end(&mut out)?;
                Ok(out)
            }
            (None, Source::Memory(data)) => {
                let from = usize::try_from(start).unwrap_or(usize::MAX).min(data.len());
                let to = from
                    .saturating_add(usize::try_from(len).unwrap_or(usize::MAX))
                    .min(data.len());
                Ok(data[from..to].to_vec())
            }
            (None, Source::File(_)) => Ok(Vec::new()),
        }
    }
}
