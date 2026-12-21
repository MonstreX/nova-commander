//! A private temporary file that goes with its owner: a file of a phone that gives only whole ones, one
//! that waits to be sent to a phone.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

use nc_plugin_sdk::system::temp_file;

pub struct Scratch {
    path: PathBuf,
    /// Let go before the file is deleted.
    file: Option<File>,
    size: u64,
}

impl Scratch {
    pub fn new() -> io::Result<Self> {
        let (path, file) = temp_file("nc-phone", "")?;
        Ok(Self {
            path,
            file: Some(file),
            size: 0,
        })
    }

    #[cfg(test)]
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    fn file(&mut self) -> io::Result<&mut File> {
        (self.file.as_mut()).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }

    /// `data` at the file's end.
    pub fn add(&mut self, data: &[u8]) -> io::Result<()> {
        let end = self.size;
        let file = self.file()?;
        file.seek(SeekFrom::Start(end))?;
        file.write_all(data)?;
        self.size += data.len() as u64;
        Ok(())
    }

    /// At most `length` bytes from `offset`; none at the end.
    pub fn part(&mut self, offset: u64, length: usize) -> io::Result<Vec<u8>> {
        let mut data = Vec::new();
        let file = self.file()?;
        file.seek(SeekFrom::Start(offset))?;
        file.take(length as u64).read_to_end(&mut data)?;
        Ok(data)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        self.file = None;
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_written_read_and_gone() {
        let mut scratch = Scratch::new().unwrap();
        let path = scratch.path().to_path_buf();
        scratch.add(b"one").unwrap();
        assert_eq!(scratch.part(1, 10).unwrap(), b"ne");
        scratch.add(b" two").unwrap();
        assert_eq!(scratch.size(), 7);
        assert_eq!(scratch.part(0, 5).unwrap(), b"one t");
        assert!(scratch.part(7, 5).unwrap().is_empty());
        assert!(path.exists());
        drop(scratch);
        assert!(!path.exists());
    }
}
