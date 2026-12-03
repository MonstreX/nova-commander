//! LookDBF's DBF export (`ExpDbf`, `dbBase::AddF`, `AddNull`, `Create`) and import (`Import`): a new
//! table of the shown fields (their names as the columns show them, `_NullFlags` made anew for the
//! nullable and variable length ones) with the exported records; the records of another table whose
//! fields match by name, kind, length and decimals appended to this one.

use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use crate::export::Export;
use crate::look::Look;
use crate::table::{self, Field, Table};
use crate::value;

/// After the last record.
const END_OF_FILE: u8 = 0x1a;

/// Visual FoxPro's kinds: their header holds the 263 bytes of the database's backlink.
fn is_visual_foxpro(kind: u8) -> bool {
    matches!(kind, 0x30..=0x32)
}

/// A field's descriptor for the new table: its name (10 bytes at most), its place in the record.
fn descriptor_of(field: &Field, name: &[u8], offset: usize) -> [u8; 32] {
    let mut descriptor = field.descriptor;
    descriptor[..11].fill(0);
    let len = name.len().min(10);
    descriptor[..len].copy_from_slice(&name[..len]);
    let offset = u32::try_from(offset).unwrap_or(0);
    descriptor[12..16].copy_from_slice(&offset.to_le_bytes());
    descriptor
}

/// `_NullFlags`' descriptor of `bits` bits at `offset`.
fn null_flags_descriptor(bits: usize, offset: usize) -> [u8; 32] {
    let mut descriptor = [0u8; 32];
    descriptor[..10].copy_from_slice(b"_NullFlags");
    descriptor[11] = b'0';
    descriptor[12..16].copy_from_slice(&u32::try_from(offset).unwrap_or(0).to_le_bytes());
    descriptor[16] = u8::try_from(bits.div_ceil(8)).unwrap_or(u8::MAX);
    descriptor[18] = 0x05;
    descriptor
}

/// `bytes` fitted to `len`: cut, or padded with blanks.
fn fitted(mut bytes: Vec<u8>, len: usize) -> Vec<u8> {
    bytes.resize(len, b' ');
    bytes
}

impl Look {
    /// The DBF file of the shown fields (a dummy field's bytes left out) and the records given; the
    /// kind the table's or the one typed; the names and text values recoded unless the coding is the
    /// table's. How many records it holds.
    pub fn write_dbf(
        &mut self,
        path: &Path,
        export: &Export,
        records: &[u32],
        encode: &dyn Fn(&str) -> Vec<u8>,
    ) -> io::Result<u32> {
        let chars = self.chars;
        let recode = |bytes: &[u8]| -> Vec<u8> {
            if export.coding == 0 {
                bytes.to_vec()
            } else {
                let text: String = bytes.iter().map(|&b| chars[usize::from(b)]).collect();
                encode(&text)
            }
        };
        let sources: Vec<(Field, Vec<u8>)> = (0..self.columns.shown.len())
            .filter_map(|column| {
                let field = self.field_of(column)?;
                (field.kind != b'#')
                    .then(|| (field.clone(), recode(&self.columns.shown[column].name)))
            })
            .collect();
        if sources.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "No fields"));
        }
        let kind = (export.file_type)
            .then(|| u8::from_str_radix(export.kind.trim(), 16).ok())
            .flatten()
            .unwrap_or(self.table.header.kind);
        let (head, record_len) = self.dbf_head(kind, &sources);
        let (_, fields, _) = table::parse(&head)?;
        let mut out = BufWriter::new(File::create(path)?);
        out.write_all(&head)?;
        let mut count = 0u32;
        if !export.empty {
            for &number in records {
                let record = self.table.record(number)?;
                out.write_all(&self.dbf_record(&record, &sources, &fields, record_len, &recode))?;
                count += 1;
            }
        }
        out.write_all(&[END_OF_FILE])?;
        let mut file = out.into_inner().map_err(|err| err.into_error())?;
        file.seek(SeekFrom::Start(4))?;
        file.write_all(&count.to_le_bytes())?;
        file.flush()?;
        Ok(count)
    }

    /// The new table's header of `kind` with the fields of `sources` (each with its name), a
    /// `_NullFlags` for the nullable and variable length ones; its record's length.
    fn dbf_head(&self, kind: u8, sources: &[(Field, Vec<u8>)]) -> (Vec<u8>, usize) {
        let mut descriptors = Vec::new();
        let mut offset = 1;
        let mut bits = 0;
        for (field, name) in sources {
            descriptors.push(descriptor_of(field, name, offset));
            offset += field.len;
            bits += usize::from(matches!(field.kind, b'V' | b'Q'))
                + usize::from(field.flags & 0x02 != 0);
        }
        if bits > 0 {
            descriptors.push(null_flags_descriptor(bits, offset));
            offset += bits.div_ceil(8);
        }
        let extension = if !is_visual_foxpro(kind) {
            vec![0x0D]
        } else if self.table.extension.len() > 1 {
            self.table.extension.clone()
        } else {
            let mut backlink = vec![0u8; 264];
            backlink[0] = 0x0D;
            backlink
        };
        let start = 32 + 32 * descriptors.len() + extension.len();
        let mut head = self.table.header.raw.to_vec();
        head[0] = kind;
        head[4..8].fill(0);
        let word = |n: usize| u16::try_from(n).unwrap_or(u16::MAX).to_le_bytes();
        head[8..10].copy_from_slice(&word(start));
        head[10..12].copy_from_slice(&word(offset));
        for descriptor in &descriptors {
            head.extend_from_slice(descriptor);
        }
        head.extend_from_slice(&extension);
        (head, offset)
    }

    /// The new table's record of `len` bytes from `record` of this one: each source's bytes in its
    /// target field (a text recoded), the null and short bits carried.
    fn dbf_record(
        &self,
        record: &[u8],
        sources: &[(Field, Vec<u8>)],
        fields: &[Field],
        len: usize,
        recode: &dyn Fn(&[u8]) -> Vec<u8>,
    ) -> Vec<u8> {
        let flags = fields
            .iter()
            .find(|field| field.kind == b'0')
            .map(|field| field.offset);
        let null_flags = self.table.null_flags;
        let mut written = vec![b' '; len];
        written[0] = record[0];
        if let Some(at) = flags {
            written[at..len].fill(0);
        }
        let set = |bit: Option<table::Bit>, on: bool, written: &mut Vec<u8>| {
            if let (Some(at), Some(bit), true) = (flags, bit, on) {
                written[at + bit.byte] |= bit.mask;
            }
        };
        for ((source, _), target) in sources.iter().zip(fields) {
            let bytes = value::bytes(source, record);
            let bytes = if source.is_char() {
                recode(bytes)
            } else {
                bytes.to_vec()
            };
            let place = target.offset..target.offset + target.len;
            written[place].copy_from_slice(&fitted(bytes, target.len));
            let null = value::is_null(source, record, null_flags);
            set(target.null, null, &mut written);
            let short = value::is_short(source, record, null_flags);
            set(target.varying, short, &mut written);
        }
        written
    }

    /// Shift+F9: the records of the table at `path` appended, each field of this table that one of
    /// its has (the same name, kind, length and decimals) taking its bytes, the others empty; how many
    /// (none when no field matches; LookDBF's `Import`).
    pub fn import(&mut self, path: &Path) -> io::Result<u32> {
        let mut source = Table::open(path)?;
        // `_NullFlags` is not a field of the data: its bits are carried one by one below (hardening:
        // its bytes copied last undid them).
        let pairs: Vec<(Field, Field)> = (self.table.fields.iter())
            .filter(|field| field.kind != b'0')
            .filter_map(|field| {
                let other = source.fields.iter().find(|other| {
                    other.name == field.name
                        && other.kind == field.kind
                        && other.len == field.len
                        && other.decimals == field.decimals
                })?;
                Some((field.clone(), other.clone()))
            })
            .collect();
        if pairs.is_empty() || source.count == 0 {
            return Ok(0);
        }
        let blank = self.table.blank_record();
        let first = self.table.count;
        let (from_flags, to_flags) = (source.null_flags, self.table.null_flags);
        let mut records = (1..=source.count).map(|number| {
            let record = source.record(number)?;
            let mut written = blank.clone();
            written[0] = record[0];
            for (field, other) in &pairs {
                let bytes = value::bytes(other, &record);
                written[field.offset..field.offset + bytes.len()].copy_from_slice(bytes);
                // The null and short bits carried (review M5: a full V value read as short).
                let null = value::is_null(other, &record, from_flags);
                put_bit(&mut written, to_flags, field.null, null);
                let short = value::is_short(other, &record, from_flags);
                put_bit(&mut written, to_flags, field.varying, short);
            }
            Ok(written)
        });
        let count = self.table.append_all(&mut records)?;
        self.records.grow(self.table.count);
        self.records.go_to(first + 1);
        Ok(count)
    }
}

/// A field's bit in the record's `_NullFlags` (at `flags`) set or cleared.
fn put_bit(record: &mut [u8], flags: Option<usize>, bit: Option<table::Bit>, on: bool) {
    let (Some(at), Some(bit)) = (flags, bit) else {
        return;
    };
    if let Some(byte) = record.get_mut(at + bit.byte) {
        if on {
            *byte |= bit.mask;
        } else {
            *byte &= !bit.mask;
        }
    }
}

impl Table {
    /// `records` after the last one, the end-of-file mark, the header's count once at the end; how
    /// many were written.
    pub fn append_all(
        &mut self,
        records: &mut dyn Iterator<Item = io::Result<Vec<u8>>>,
    ) -> io::Result<u32> {
        if !self.writable {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "The table is read only",
            ));
        }
        let at = u64::from(self.header.start)
            + u64::from(self.count) * u64::from(self.header.record_len);
        self.file.seek(SeekFrom::Start(at))?;
        let mut out = BufWriter::new(&mut self.file);
        let mut count = 0u32;
        let mut failed = None;
        for record in records {
            match record.and_then(|record| out.write_all(&record)) {
                Ok(()) => count += 1,
                Err(err) => {
                    failed = Some(err);
                    break;
                }
            }
        }
        out.write_all(&[END_OF_FILE])?;
        out.flush()?;
        drop(out);
        self.count += count;
        self.header.records = self.count;
        self.save_header()?;
        failed.map_or(Ok(count), Err)
    }
}

#[cfg(test)]
#[path = "out_tests.rs"]
mod tests;
