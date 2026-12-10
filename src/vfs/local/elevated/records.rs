//! The entries of a folder the helper read (`Request::ReadDirectory`, FAR's `enum_files` through its
//! elevation): each record whole, as `platform::files::read_directory` gave it, many to a frame. A name
//! is one plain name (no separator, not `.` or `..`); a text and a time as the `Set` request's fields.

use std::ffi::OsString;
use std::io;
use std::path::{Component, Path};

use super::setting::{put_text, put_time};
use super::{Fields, malformed};
use crate::platform::elevation::{decode_path, encode_path};
use crate::platform::files::{Attributes, DirectoryRecord, LinkKind};

/// A frame of records is sent once it is this long (a record is far shorter than the rest of a frame).
pub(super) const BATCH_BYTES: usize = super::MAX_FRAME / 2;

const NO_LINK: u8 = 0;
const SYMLINK: u8 = 1;
const JUNCTION: u8 = 2;
const REPARSE: u8 = 3;

fn put_number(fields: &mut Vec<u8>, number: u64) {
    fields.extend_from_slice(&number.to_le_bytes());
}

fn put_optional_number(fields: &mut Vec<u8>, number: Option<u64>) {
    fields.push(u8::from(number.is_some()));
    put_number(fields, number.unwrap_or(0));
}

fn put_optional_text(fields: &mut Vec<u8>, text: Option<&str>) -> io::Result<()> {
    fields.push(u8::from(text.is_some()));
    put_text(fields, text.unwrap_or(""))
}

/// One record onto `fields`.
pub(super) fn put_record(fields: &mut Vec<u8>, record: &DirectoryRecord) -> io::Result<()> {
    let name = encode_path(Path::new(&record.name));
    fields.extend_from_slice(
        &u32::try_from(name.len())
            .map_err(|_| malformed())?
            .to_le_bytes(),
    );
    fields.extend_from_slice(&name);
    let (windows, mode, flags) = record.attributes.to_wire();
    fields.extend_from_slice(&windows.to_le_bytes());
    fields.extend_from_slice(&mode.to_le_bytes());
    fields.push(flags);
    put_number(fields, record.size);
    put_optional_number(fields, record.allocated);
    for time in [
        record.created,
        record.accessed,
        record.modified,
        record.changed,
    ] {
        put_time(fields, time);
    }
    match record.link {
        None => fields.push(NO_LINK),
        Some(LinkKind::Symlink) => fields.push(SYMLINK),
        Some(LinkKind::Junction) => fields.push(JUNCTION),
        Some(LinkKind::Reparse(tag)) => {
            fields.push(REPARSE);
            fields.extend_from_slice(&tag.to_le_bytes());
        }
    }
    put_optional_text(fields, record.owner.as_deref())?;
    put_optional_text(fields, record.group.as_deref())
}

impl Fields<'_> {
    fn word(&mut self) -> io::Result<u32> {
        let bytes: [u8; 4] = self.bytes(4)?.try_into().map_err(|_| malformed())?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn optional_number(&mut self) -> io::Result<Option<u64>> {
        let given = self.flag()?;
        let number = self.number()?;
        Ok(given.then_some(number))
    }

    fn optional_text(&mut self) -> io::Result<Option<String>> {
        let given = self.flag()?;
        let text = self.text()?;
        Ok(given.then_some(text))
    }

    /// One entry's own name: nothing that would lead out of the folder.
    fn name(&mut self) -> io::Result<OsString> {
        let length = self.word()? as usize;
        let name = decode_path(self.bytes(length)?).ok_or_else(malformed)?;
        let mut components = name.components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(_)), None) => Ok(name.into_os_string()),
            _ => Err(malformed()),
        }
    }

    fn record(&mut self) -> io::Result<DirectoryRecord> {
        let name = self.name()?;
        let attributes = Attributes::from_wire(self.word()?, self.word()?, self.byte()?);
        let size = self.number()?;
        let allocated = self.optional_number()?;
        let [created, accessed, modified, changed] =
            [self.time()?, self.time()?, self.time()?, self.time()?];
        let link = match self.byte()? {
            NO_LINK => None,
            SYMLINK => Some(LinkKind::Symlink),
            JUNCTION => Some(LinkKind::Junction),
            REPARSE => Some(LinkKind::Reparse(self.word()?)),
            _ => return Err(malformed()),
        };
        Ok(DirectoryRecord {
            name,
            attributes,
            size,
            allocated,
            created,
            accessed,
            modified,
            changed,
            link,
            owner: self.optional_text()?,
            group: self.optional_text()?,
        })
    }
}

/// Every record of a frame, handed to `found` in order.
pub(super) fn read_records(bytes: &[u8], found: &mut dyn FnMut(DirectoryRecord)) -> io::Result<()> {
    let mut fields = Fields(bytes);
    while !fields.0.is_empty() {
        found(fields.record()?);
    }
    Ok(())
}
