//! A value typed into a field as LookDBF writes it (`SetField`, `SetEmpty`, `SetLeft`, `SetRight`,
//! `SetNull`, `db_use.cpp`): text left-aligned, numbers right-aligned with their decimals, dates and
//! date-times read in the user's formats, binary kinds as Visual FoxPro keeps them; blanks only the
//! field's empty value.

use crate::dates;
use crate::numbers;
use crate::table::{Bit, Field};
use crate::value::Formats;

fn set_bit(record: &mut [u8], flags: Option<usize>, bit: Option<Bit>, on: bool) {
    let (Some(flags), Some(bit)) = (flags, bit) else {
        return;
    };
    if let Some(byte) = record.get_mut(flags + bit.byte) {
        if on {
            *byte |= bit.mask;
        } else {
            *byte &= !bit.mask;
        }
    }
}

/// The field null (Ctrl+Del; LookDBF's `SetNull`): only a nullable one; whether it is.
pub fn set_null(field: &Field, record: &mut [u8], flags: Option<usize>) -> bool {
    if field.null.is_none() || flags.is_none() {
        return false;
    }
    set_bit(record, flags, field.null, true);
    true
}

fn slot<'r>(field: &Field, record: &'r mut [u8]) -> &'r mut [u8] {
    let end = (field.offset + field.len).min(record.len());
    let start = field.offset.min(end);
    &mut record[start..end]
}

/// A binary value's first bytes put in its slot, as many as both have (a malformed header's field of
/// another length neither panics nor runs into the next field: review M6).
fn put_bytes(slot: &mut [u8], bytes: &[u8]) {
    let count = slot.len().min(bytes.len());
    slot[..count].copy_from_slice(&bytes[..count]);
}

/// The field's empty value: blanks, zeros for binary kinds (LookDBF's `SetEmpty`).
pub fn set_empty(field: &Field, record: &mut [u8], flags: Option<usize>) {
    let binary = matches!(field.kind, b'M' | b'0' | b'I' | b'B' | b'Y' | b'G')
        || field.kind == b'T' && field.len == 8;
    let filler = if binary { 0 } else { b' ' };
    let slot = slot(field, record);
    slot.fill(filler);
    if field.varying.is_some() {
        if let Some(last) = slot.last_mut() {
            *last = 0;
        }
        set_bit(record, flags, field.varying, true);
    }
}

/// `text` (the table's bytes) from the field's start; a `V` / `Q` shorter one its length in its last
/// byte (LookDBF's `SetLeft`).
fn set_left(field: &Field, record: &mut [u8], flags: Option<usize>, text: &[u8]) {
    let slot = slot(field, record);
    let len = text.len().min(slot.len());
    slot[..len].copy_from_slice(&text[..len]);
    if field.varying.is_some() {
        let short = len < slot.len();
        if short && let Some(last) = slot.last_mut() {
            *last = len as u8;
        }
        set_bit(record, flags, field.varying, short);
    }
}

/// `text` against the field's end (LookDBF's `SetRight`).
fn set_right(field: &Field, record: &mut [u8], text: &[u8]) {
    let slot = slot(field, record);
    let len = text.len().min(slot.len());
    let start = slot.len() - len;
    slot[start..].copy_from_slice(&text[text.len() - len..]);
}

/// `text` (as the edit line has it, the table's bytes) written into the field (LookDBF's `SetField`);
/// the field no longer null.
pub fn set_field(
    field: &Field,
    record: &mut [u8],
    flags: Option<usize>,
    formats: &Formats,
    text: &[u8],
) {
    set_bit(record, flags, field.null, false);
    let width = crate::value::width(field, formats);
    let Some(first) = text.iter().take(width).position(|&b| b != b' ') else {
        set_empty(field, record, flags);
        return;
    };
    let shown = String::from_utf8_lossy(text).into_owned();
    let rest = String::from_utf8_lossy(&text[first..]).into_owned();
    match field.kind {
        b'T' | b'D' => set_date(field, record, flags, formats, &shown, first),
        b'I' => {
            let value = numbers::scaled(&rest, 0, 0) as i32;
            put_bytes(slot(field, record), &value.to_le_bytes());
        }
        b'B' => {
            let value = numbers::double(&rest);
            put_bytes(slot(field, record), &value.to_le_bytes());
        }
        b'Y' => {
            let value = numbers::scaled(&rest, 0, 4);
            put_bytes(slot(field, record), &value.to_le_bytes());
        }
        b'G' | b'M' | b'P' => {}
        b'N' | b'F' => {
            let decimals = u32::from(field.decimals);
            let value = numbers::scaled(&rest, 0, decimals);
            let number = numbers::unscaled(value, field.len, decimals);
            set_empty(field, record, flags);
            set_right(field, record, number.as_bytes());
        }
        b'0' => {
            let bytes = hex_bytes(&shown, field.len);
            slot(field, record).copy_from_slice(&bytes);
        }
        _ => {
            set_empty(field, record, flags);
            set_left(field, record, flags, text);
        }
    }
}

/// A date (`D`, `yyyymmdd`) or a date-time (`T`: Visual FoxPro's Julian day and milliseconds, or
/// dBase's `yyyymmddhhmmss`) typed in the user's format; text not from the line's start or an
/// impossible date: empty.
fn set_date(
    field: &Field,
    record: &mut [u8],
    flags: Option<usize>,
    formats: &Formats,
    text: &str,
    first: usize,
) {
    let format = if field.kind == b'D' {
        &formats.date
    } else {
        &formats.time
    };
    let stamp = (first == 0).then(|| format.read(text)).flatten();
    let Some(stamp) = stamp else {
        set_empty(field, record, flags);
        return;
    };
    let digits = format!(
        "{:04}{:02}{:02}{:02}{:02}{:02}",
        stamp.year, stamp.month, stamp.day, stamp.hour, stamp.minute, stamp.second
    );
    let slot = slot(field, record);
    if field.kind == b'D' {
        let len = slot.len().min(8);
        slot[..len].copy_from_slice(&digits.as_bytes()[..len]);
    } else if field.len == 8 {
        let (day, millis) = dates::to_julian(&stamp);
        slot[..4].copy_from_slice(&day.to_le_bytes());
        slot[4..].copy_from_slice(&millis.to_le_bytes());
    } else {
        let len = slot.len().min(14);
        slot[..len].copy_from_slice(&digits.as_bytes()[..len]);
    }
}

/// `len` bytes of the hex digits in `text` (LookDBF's `Hex_Bin`): a digit missing 0.
fn hex_bytes(text: &str, len: usize) -> Vec<u8> {
    let digits: Vec<u8> = (text.chars())
        .filter_map(|ch| ch.to_digit(16))
        .map(|digit| digit as u8)
        .collect();
    (0..len)
        .map(|at| {
            let high = digits.get(at * 2).copied().unwrap_or(0);
            let low = digits.get(at * 2 + 1).copied().unwrap_or(0);
            high << 4 | low
        })
        .collect()
}

#[cfg(test)]
#[path = "set_tests.rs"]
mod tests;
