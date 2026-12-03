//! A DBF table as LookDBF reads it (`dbBase::Open`, `db_use.cpp`): its 32-byte header, the fields'
//! descriptors up to the 0x0D that ends them, what follows them up to the first record (the header's
//! extension: Visual FoxPro's backlink), the record's bytes past the fields as dummy fields `#n#`, and
//! the `_NullFlags` field's bits of the nullable and variable length fields. Records are read by their
//! number, one at a time, so a table of any size opens at once.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The first byte of a record deleted (marked for Ctrl+F2's pack).
pub const DELETED: u8 = b'*';

/// A bit of the `_NullFlags` field: its byte in the field and its mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bit {
    pub byte: usize,
    pub mask: u8,
}

/// A field as its descriptor tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// Its name's bytes up to the first zero.
    pub name: Vec<u8>,
    /// `C`, `N`, `D`... (`#` a dummy field of the record's bytes past the fields).
    pub kind: u8,
    /// Where it starts in the record (the deletion flag is byte 0).
    pub offset: usize,
    /// Its bytes (a `C` field's length is its length and decimals bytes together, as LookDBF's
    /// `cfilen`).
    pub len: usize,
    pub decimals: u8,
    /// Visual FoxPro's flags: 0x01 system, 0x02 nullable, 0x04 binary.
    pub flags: u8,
    /// Its null bit, when it is nullable and the table has `_NullFlags`.
    pub null: Option<Bit>,
    /// A `V` / `Q` field's bit telling its value is shorter than the field (its length in its last
    /// byte then).
    pub varying: Option<Bit>,
    /// The descriptor's 32 bytes as read (kept for writing the header back); a dummy field's are zero.
    pub descriptor: [u8; 32],
}

impl Field {
    /// The name as text (field names are ASCII; another byte as Latin-1).
    pub fn name_text(&self) -> String {
        self.name.iter().map(|&byte| char::from(byte)).collect()
    }

    /// `C`, `V`, `Q`: text of the table's code page (LookDBF's `FiChar`).
    pub fn is_char(&self) -> bool {
        matches!(self.kind, b'C' | b'V' | b'Q')
    }

    /// A number the sums add (LookDBF's `Numeric`).
    pub fn is_numeric(&self) -> bool {
        matches!(self.kind, b'N' | b'F' | b'I' | b'B' | b'Y')
    }
}

/// The table's header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// The table's kind: 0x03 dBase III, 0x83 with a memo, 0x8B dBase IV with a memo, 0xF5 FoxPro with
    /// a memo, 0x30-0x32 Visual FoxPro...
    pub kind: u8,
    /// The last update: years since 1900, month, day.
    pub updated: [u8; 3],
    pub records: u32,
    /// Where the first record starts.
    pub start: u16,
    pub record_len: u16,
    /// The language driver's id (byte 29).
    pub language: u8,
    /// The header's 32 bytes as read.
    pub raw: [u8; 32],
}

/// Why a file is not a table.
fn bad() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Not a DBF table")
}

/// The header, the fields and the header's extension (its 0x0D first) of the bytes `head` (the file's
/// first `start` bytes at least).
pub fn parse(head: &[u8]) -> io::Result<(Header, Vec<Field>, Vec<u8>)> {
    let raw: [u8; 32] = head
        .get(..32)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(bad)?;
    let word = |at: usize| u16::from_le_bytes([raw[at], raw[at + 1]]);
    let header = Header {
        kind: raw[0],
        updated: [raw[1], raw[2], raw[3]],
        records: u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]),
        start: word(8),
        record_len: word(10),
        language: raw[29],
        raw,
    };
    let start = usize::from(header.start);
    let record_len = usize::from(header.record_len);
    if record_len == 0 || start <= 64 || head.len() < start {
        return Err(bad());
    }
    let mut fields = Vec::new();
    let mut offset = 1;
    let mut at = 32;
    loop {
        if at + 1 > start {
            return Err(bad());
        }
        let Some(descriptor) = head.get(at..at + 32) else {
            // The 0x0D alone as the header's last byte.
            if head.get(at) == Some(&0x0D) {
                break;
            }
            return Err(bad());
        };
        if descriptor[0] == 0x0D {
            break;
        }
        let field = field_of(descriptor.try_into().map_err(|_| bad())?, offset);
        offset += field.len;
        fields.push(field);
        at += 32;
    }
    if offset > record_len || fields.is_empty() {
        return Err(bad());
    }
    let mut dummy = 0;
    while offset < record_len {
        let len = (record_len - offset).min(255);
        dummy += 1;
        fields.push(Field {
            name: format!("#{dummy}#").into_bytes(),
            kind: b'#',
            offset,
            len,
            decimals: 0,
            flags: 0,
            null: None,
            varying: None,
            descriptor: [0; 32],
        });
        offset += len;
    }
    let mut extension = head[at..start].to_vec();
    if let Some(first) = extension.first_mut() {
        *first = 0x0D;
    }
    null_bits(&mut fields);
    Ok((header, fields, extension))
}

fn field_of(descriptor: [u8; 32], offset: usize) -> Field {
    let name_len = descriptor[..11].iter().position(|&b| b == 0).unwrap_or(11);
    let kind = descriptor[11];
    let (length, decimals) = (descriptor[16], descriptor[17]);
    let len = if kind == b'C' {
        usize::from(length) + (usize::from(decimals) << 8)
    } else {
        usize::from(length)
    };
    Field {
        name: descriptor[..name_len].to_vec(),
        kind,
        offset,
        len,
        decimals: if kind == b'C' { 0 } else { decimals },
        flags: descriptor[18],
        null: None,
        varying: None,
        descriptor,
    }
}

/// The `_NullFlags` field's bits, in the fields' order: a variable length field's first, then a
/// nullable field's.
fn null_bits(fields: &mut [Field]) {
    let has_flags = fields
        .iter()
        .any(|field| field.flags & 0x05 == 0x05 && field.name.eq_ignore_ascii_case(b"_NullFlags"));
    if !has_flags {
        return;
    }
    let mut bit = Bit { byte: 0, mask: 1 };
    let take = |bit: &mut Bit| {
        let taken = *bit;
        *bit = if bit.mask == 0x80 {
            Bit {
                byte: bit.byte + 1,
                mask: 1,
            }
        } else {
            Bit {
                byte: bit.byte,
                mask: bit.mask << 1,
            }
        };
        taken
    };
    for field in fields.iter_mut() {
        if matches!(field.kind, b'V' | b'Q') {
            field.varying = Some(take(&mut bit));
        }
        if field.flags & 0x02 != 0 {
            field.null = Some(take(&mut bit));
        }
    }
}

/// An open table.
#[derive(Debug)]
pub struct Table {
    pub(crate) file: File,
    pub path: PathBuf,
    pub header: Header,
    pub fields: Vec<Field>,
    pub extension: Vec<u8>,
    /// The `_NullFlags` field's place in a record.
    pub null_flags: Option<usize>,
    /// The records the file holds (the header's count, fewer when the file was cut short).
    pub count: u32,
    /// Opened for writing.
    pub writable: bool,
}

impl Table {
    /// The table at `path`, read only.
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::open_as(path, false)
    }

    /// The table at `path` for writing too when `write` (LookDBF's `Open` with `ronly` off): read only
    /// when it cannot be written (`writable` tells).
    pub fn open_as(path: &Path, write: bool) -> io::Result<Self> {
        let written = write
            .then(|| File::options().read(true).write(true).open(path).ok())
            .flatten();
        let writable = written.is_some();
        let mut file = match written {
            Some(file) => file,
            None => File::open(path)?,
        };
        let mut first = [0u8; 32];
        file.read_exact(&mut first).map_err(|_| bad())?;
        let start = usize::from(u16::from_le_bytes([first[8], first[9]]));
        let mut head = vec![0u8; start.max(32)];
        head[..32].copy_from_slice(&first);
        file.read_exact(&mut head[32..]).map_err(|_| bad())?;
        let (header, fields, extension) = parse(&head)?;
        let null_flags = (fields.iter())
            .find(|field| {
                field.flags & 0x05 == 0x05 && field.name.eq_ignore_ascii_case(b"_NullFlags")
            })
            .map(|field| field.offset);
        let size = file.metadata()?.len();
        let held = size.saturating_sub(u64::from(header.start)) / u64::from(header.record_len);
        let count = header.records.min(u32::try_from(held).unwrap_or(u32::MAX));
        Ok(Self {
            file,
            path: path.to_path_buf(),
            header,
            fields,
            extension,
            null_flags,
            count,
            writable,
        })
    }

    /// The record `number` (from 1): its bytes, the deletion flag first.
    pub fn record(&mut self, number: u32) -> io::Result<Vec<u8>> {
        if number == 0 || number > self.count {
            return Err(io::Error::new(io::ErrorKind::NotFound, "No such record"));
        }
        let len = usize::from(self.header.record_len);
        let at = u64::from(self.header.start) + u64::from(number - 1) * len as u64;
        self.file.seek(SeekFrom::Start(at))?;
        let mut record = vec![0u8; len];
        self.file.read_exact(&mut record)?;
        Ok(record)
    }
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
