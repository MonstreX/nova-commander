//! A field's value as LookDBF shows it (`FiDisp`, `FiWidth`, `FiType`, `Accum`, `db_use.cpp`): its bytes
//! in the table's code page for text, else as LookDBF writes each kind (`I` right-aligned in 11, `B` as
//! C's `%21.*g`, `Y` with 4 decimals in 21, dates in the user's formats, `Memo` / `Gnrl` / `Pict`
//! markers, `_NullFlags` in hex, `Null` for a null value).

use crate::dates::{self, DateFormat};
use crate::numbers;
use crate::table::{Bit, Field};

/// The date and the date-time formats values are shown in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formats {
    pub date: DateFormat,
    pub time: DateFormat,
}

impl Default for Formats {
    fn default() -> Self {
        Self {
            date: DateFormat::parse("dd/mm/yyyy"),
            time: DateFormat::parse("dd/mm/yyyy-hh:mi:se"),
        }
    }
}

fn bit_set(record: &[u8], flags: Option<usize>, bit: Option<Bit>) -> bool {
    match (flags, bit) {
        (Some(flags), Some(bit)) => record
            .get(flags + bit.byte)
            .is_some_and(|b| b & bit.mask != 0),
        _ => false,
    }
}

/// The field's value is null (LookDBF's `FiNull`); `flags` the `_NullFlags` field's place.
pub fn is_null(field: &Field, record: &[u8], flags: Option<usize>) -> bool {
    bit_set(record, flags, field.null)
}

/// A `V` / `Q` value shorter than its field (its length in its last byte; LookDBF's `FiNotFull`).
pub fn is_short(field: &Field, record: &[u8], flags: Option<usize>) -> bool {
    bit_set(record, flags, field.varying)
}

/// The field's bytes in the record (fewer at a record cut short).
pub fn bytes<'r>(field: &Field, record: &'r [u8]) -> &'r [u8] {
    let end = (field.offset + field.len).min(record.len());
    record.get(field.offset..end).unwrap_or(&[])
}

fn array<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let mut array = [0u8; N];
    let len = bytes.len().min(N);
    array[..len].copy_from_slice(&bytes[..len]);
    array
}

/// The value as shown: bytes of the table's code page (only text fields' may be past ASCII; LookDBF's
/// `FiDisp`); `null` false: the stored value of a null one too (an edit line's).
pub fn shown(
    field: &Field,
    record: &[u8],
    flags: Option<usize>,
    formats: &Formats,
    null: bool,
) -> Vec<u8> {
    if null && is_null(field, record, flags) {
        return b"Null".to_vec();
    }
    let raw = bytes(field, record);
    let text = match field.kind {
        b'T' if field.len == 8 => {
            let day = u32::from_le_bytes(array(&raw[..4.min(raw.len())]));
            let millis = u32::from_le_bytes(array(raw.get(4..).unwrap_or(&[])));
            formats.time.show(&dates::of_julian(day, millis))
        }
        b'T' => formats.time.show_digits(&raw[..raw.len().min(23)]),
        b'D' => formats.date.show_digits(&raw[..raw.len().min(15)]),
        b'I' => format!("{:>11}", i32::from_le_bytes(array(raw))),
        b'B' => {
            let precision = if field.decimals == 0 {
                14
            } else {
                usize::from(field.decimals)
            };
            numbers::general(f64::from_le_bytes(array(raw)), 21, precision)
        }
        b'Y' => numbers::unscaled(i64::from_le_bytes(array(raw)), 21, 4),
        b'G' => "Gnrl".to_string(),
        b'P' => "Pict".to_string(),
        b'M' => {
            let block = crate::memo::block_of(raw);
            if block == 0 {
                String::new()
            } else {
                "Memo".to_string()
            }
        }
        b'0' => raw.iter().map(|b| format!("{b:02X}")).collect(),
        _ => {
            let len = if matches!(field.kind, b'V' | b'Q') && is_short(field, record, flags) {
                usize::from(raw.last().copied().unwrap_or(0)).min(raw.len())
            } else {
                raw.len()
            };
            return raw[..len]
                .iter()
                .map(|&b| if b == 0 { b' ' } else { b })
                .collect();
        }
    };
    text.into_bytes()
}

/// The value for an edit line (LookDBF's `FiDispE`): a text's trailing blanks and a number's leading
/// ones gone.
pub fn for_edit(field: &Field, record: &[u8], flags: Option<usize>, formats: &Formats) -> Vec<u8> {
    let mut value = shown(field, record, flags, formats, false);
    match field.kind {
        b'C' | b'#' => {
            let end = value
                .iter()
                .rposition(|&b| b != b' ')
                .map_or(0, |at| at + 1);
            value.truncate(end);
        }
        b'I' | b'B' | b'Y' | b'N' | b'F' => {
            let start = value.iter().position(|&b| b != b' ').unwrap_or(value.len());
            value.drain(..start);
        }
        _ => {}
    }
    value
}

/// The column's width (LookDBF's `FiWidth`).
pub fn width(field: &Field, formats: &Formats) -> usize {
    let width = match field.kind {
        b'D' => formats.date.width(),
        b'L' => 1,
        b'M' | b'G' | b'P' => 4,
        b'T' => formats.time.width(),
        b'0' => field.len * 2,
        b'I' => 11,
        b'B' | b'Y' => 21,
        _ => field.len,
    };
    if field.null.is_some() {
        width.max(4)
    } else {
        width
    }
}

/// The field's kind as F2's structure shows it (LookDBF's `FiType`): `N  8.2  Number`.
pub fn kind_line(field: &Field) -> String {
    let name = match field.kind {
        b'C' => "Character",
        b'N' => "Number",
        b'D' => "Date",
        b'L' => "Logical",
        b'M' => "Memo",
        b'T' => "DateTime",
        b'I' => "Integer",
        b'F' => "Float",
        b'B' => "Double",
        b'Y' => "Currency",
        b'0' => "System",
        b'G' => "General",
        b'P' => "Picture",
        b'V' => "VarChar",
        b'Q' => "VarBinary",
        b'#' => "Dummy",
        _ => "Unknown",
    };
    let kind = char::from(field.kind);
    let mut line = if field.kind == b'C' {
        format!("{kind}{:5}  {name}", field.len)
    } else {
        format!("{kind}{:3}.{}  {name}", field.len, field.decimals)
    };
    if field.null.is_some() {
        line.push_str(" Null");
    }
    line
}

/// A sum of a numeric field over records (LookDBF's `dbVal`: an integer scaled by the field's
/// decimals, or a double).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sum {
    Scaled(i64),
    Double(f64),
}

/// The empty sum of `field`'s kind.
pub fn zero(field: &Field) -> Sum {
    match field.kind {
        b'B' => Sum::Double(0.0),
        b'N' | b'F' if field.len >= 21 => Sum::Double(0.0),
        _ => Sum::Scaled(0),
    }
}

/// `sum` with the field's value in `record` added (LookDBF's `Accum`).
pub fn add(sum: Sum, field: &Field, record: &[u8]) -> Sum {
    let raw = bytes(field, record);
    match (sum, field.kind) {
        (Sum::Scaled(total), b'I') => {
            Sum::Scaled(total.saturating_add(i64::from(i32::from_le_bytes(array(raw)))))
        }
        (Sum::Scaled(total), b'Y') => {
            Sum::Scaled(total.saturating_add(i64::from_le_bytes(array(raw))))
        }
        (Sum::Double(total), b'B') => Sum::Double(total + f64::from_le_bytes(array(raw))),
        (Sum::Scaled(total), b'N' | b'F') => {
            Sum::Scaled(total.saturating_add(numbers::field_scaled(raw, field.decimals)))
        }
        (Sum::Double(total), b'N' | b'F') => Sum::Double(total + numbers::field_double(raw)),
        (sum, _) => sum,
    }
}

/// A sum as F6's menu shows it (LookDBF's `ShowSum`): 21 wide.
pub fn sum_text(sum: Sum, field: &Field) -> String {
    match (sum, field.kind) {
        (Sum::Scaled(total), b'I') => numbers::unscaled(total, 21, 0),
        (Sum::Scaled(total), b'Y') => numbers::unscaled(total, 21, 4),
        (Sum::Scaled(total), _) => numbers::unscaled(total, 21, u32::from(field.decimals)),
        (Sum::Double(total), b'B') => {
            let precision = if field.decimals == 0 {
                14
            } else {
                usize::from(field.decimals)
            };
            numbers::general(total, 21, precision)
        }
        (Sum::Double(total), _) => format!("{total:>21.prec$}", prec = usize::from(field.decimals)),
    }
}

#[cfg(test)]
#[path = "value_tests.rs"]
mod tests;
