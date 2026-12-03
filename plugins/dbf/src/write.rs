//! A table written as LookDBF writes it (`ReWrite`, `Append`, `SaveHeader`, `PackDbf`): a record in its
//! place, one more at the end (the end-of-file mark after it), the header's 32 bytes, the deleted
//! records packed out through a new file put in the table's place.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

use crate::table::{DELETED, Table};

/// After the last record.
const END_OF_FILE: u8 = 0x1a;

fn read_only() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "The table is read only")
}

impl Table {
    fn record_at(&self, number: u32) -> u64 {
        u64::from(self.header.start) + u64::from(number - 1) * u64::from(self.header.record_len)
    }

    /// Record `number` (from 1) written in its place (LookDBF's `ReWrite`).
    pub fn write_record(&mut self, number: u32, record: &[u8]) -> io::Result<()> {
        if !self.writable {
            return Err(read_only());
        }
        if number == 0 || number > self.count {
            return Err(io::Error::new(io::ErrorKind::NotFound, "No such record"));
        }
        let at = self.record_at(number);
        self.file.seek(SeekFrom::Start(at))?;
        self.file.write_all(record)
    }

    /// `record` after the last one, the end-of-file mark after it, the header's count (LookDBF's
    /// `Append`); its number.
    pub fn append(&mut self, record: &[u8]) -> io::Result<u32> {
        if !self.writable {
            return Err(read_only());
        }
        let number = self.count + 1;
        let at = self.record_at(number);
        self.file.seek(SeekFrom::Start(at))?;
        let mut bytes = record.to_vec();
        bytes.push(END_OF_FILE);
        self.file.write_all(&bytes)?;
        self.count = number;
        self.header.records = number;
        self.save_header()?;
        Ok(number)
    }

    /// A blank record: blanks, the binary kinds' zeros (LookDBF's empty `rec` with `SetEmpty`).
    pub fn blank_record(&self) -> Vec<u8> {
        let mut record = vec![b' '; usize::from(self.header.record_len)];
        for field in &self.fields {
            crate::set::set_empty(field, &mut record, self.null_flags);
        }
        record
    }

    /// The header's 32 bytes written: the kind, the last update, the count, the index flag (LookDBF's
    /// `SaveHeader`; Shift+F2 changes them).
    pub fn save_header(&mut self) -> io::Result<()> {
        if !self.writable {
            return Err(read_only());
        }
        let header = &mut self.header;
        header.raw[0] = header.kind;
        header.raw[1..4].copy_from_slice(&header.updated);
        header.raw[4..8].copy_from_slice(&header.records.to_le_bytes());
        let raw = header.raw;
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&raw)?;
        self.file.flush()
    }

    /// The deleted records packed out (Ctrl+F2; LookDBF's `PackDbf`): the header and the kept records
    /// into a new file beside the table, which then takes its place; the records kept.
    pub fn pack(&mut self) -> io::Result<u32> {
        if !self.writable {
            return Err(read_only());
        }
        let scratch = self.scratch_path();
        let kept = self.copy_kept(&scratch);
        let kept = match kept {
            Ok(kept) => kept,
            Err(err) => {
                let _ = std::fs::remove_file(&scratch);
                return Err(err);
            }
        };
        // The table's file closed before the new one takes its name (Windows keeps an open one).
        self.file = File::open(&scratch)?;
        if let Err(err) = std::fs::rename(&scratch, &self.path) {
            // The table as it was (review I6): its own file again, the packed copy gone.
            let original = Table::open_as(&self.path, true);
            let _ = std::fs::remove_file(&scratch);
            *self = original?;
            return Err(err);
        }
        let reopened = Table::open_as(&self.path, true)?;
        *self = reopened;
        Ok(kept)
    }

    fn scratch_path(&self) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(".pack");
        self.path.with_file_name(name)
    }

    fn copy_kept(&mut self, scratch: &std::path::Path) -> io::Result<u32> {
        let start = u64::from(self.header.start);
        let len = usize::from(self.header.record_len);
        self.file.seek(SeekFrom::Start(0))?;
        let mut head = vec![0u8; usize::from(self.header.start)];
        self.file.read_exact(&mut head)?;
        let mut out = BufWriter::new(File::create(scratch)?);
        out.write_all(&head)?;
        self.file.seek(SeekFrom::Start(start))?;
        let mut input = BufReader::new(&mut self.file);
        let mut record = vec![0u8; len];
        let mut kept = 0u32;
        for _ in 0..self.count {
            input.read_exact(&mut record)?;
            if record[0] != DELETED {
                out.write_all(&record)?;
                kept += 1;
            }
        }
        out.write_all(&[END_OF_FILE])?;
        out.seek(SeekFrom::Start(4))?;
        out.write_all(&kept.to_le_bytes())?;
        out.into_inner()
            .map_err(|err| err.into_error())?
            .sync_all()?;
        Ok(kept)
    }
}

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
