//! 7-Zip's properties as arclite names and writes them (attr.cpp: `c_prop_info`, the `format_*_prop`
//! functions, `load_arc_attr`): an archive's own on the info panel, an item's in Ctrl+A's window.

use nc_plugin_sdk::InfoLine;
use nc_plugin_sdk::sevenzip::{Archive, Prop, prop};
use nc_plugin_sdk::{Msg, msg};

use crate::item::Item;
use crate::panel::size_text;
use crate::properties::{attributes_text, posix_text};

/// arclite's names of 7-Zip's properties from `kpidPath` (3) on, in their ids' order.
const NAMES: [Msg; 102] = [
    msg!(Path2, "Path"),
    msg!(Name2, "Name"),
    msg!(Extension, "Extension"),
    msg!(Folder2, "Folder"),
    msg!(Size, "Size"),
    msg!(PackedSize, "Packed Size"),
    msg!(Attributes, "Attributes"),
    msg!(Created, "Created"),
    msg!(Accessed, "Accessed"),
    msg!(Modified, "Modified"),
    msg!(Solid2, "Solid"),
    msg!(Commented, "Commented"),
    msg!(Encrypted, "Encrypted"),
    msg!(SplitBefore, "Split Before"),
    msg!(SplitAfter, "Split After"),
    msg!(Dictionary, "Dictionary"),
    msg!(Crc, "CRC"),
    msg!(Type, "Type"),
    msg!(Anti, "Anti"),
    msg!(Method2, "Method"),
    msg!(HostOs, "Host OS"),
    msg!(FileSystem, "File System"),
    msg!(User, "User"),
    msg!(Group, "Group"),
    msg!(Block, "Block"),
    msg!(Comment, "Comment"),
    msg!(Position, "Position"),
    msg!(PathPrefix, "Path Prefix"),
    msg!(Folders, "Folders"),
    msg!(Files, "Files"),
    msg!(Version2, "Version"),
    msg!(Volume, "Volume"),
    msg!(Multivolume, "Multivolume"),
    msg!(Offset, "Offset"),
    msg!(Links, "Links"),
    msg!(Blocks, "Blocks"),
    msg!(Volumes, "Volumes"),
    msg!(TimeType, "Time Type"),
    msg!(T64Bit, "64-bit"),
    msg!(BigEndian, "Big-endian"),
    msg!(Cpu, "CPU"),
    msg!(PhysicalSize, "Physical Size"),
    msg!(HeadersSize, "Headers Size"),
    msg!(Checksum, "Checksum"),
    msg!(Characteristics, "Characteristics"),
    msg!(VirtualAddress, "Virtual Address"),
    msg!(Id, "ID"),
    msg!(ShortName, "Short Name"),
    msg!(CreatorApplication, "Creator Application"),
    msg!(SectorSize, "Sector Size"),
    msg!(Mode, "Mode"),
    msg!(SymbolicLink, "Symbolic Link"),
    msg!(Error, "Error"),
    msg!(TotalSize, "Total Size"),
    msg!(FreeSpace, "Free Space"),
    msg!(ClusterSize, "Cluster Size"),
    msg!(Label, "Label"),
    msg!(LocalName, "Local Name"),
    msg!(Provider, "Provider"),
    msg!(NtSecurity, "NT Security"),
    msg!(AlternateStream, "Alternate Stream"),
    msg!(Aux, "Aux"),
    msg!(Deleted, "Deleted"),
    msg!(IsTree, "Is Tree"),
    msg!(Sha1, "SHA-1"),
    msg!(Sha256, "SHA-256"),
    msg!(ErrorType, "Error Type"),
    msg!(Errors2, "Errors"),
    msg!(Errors2, "Errors"),
    msg!(Warnings2, "Warnings"),
    msg!(Warning, "Warning"),
    msg!(Streams, "Streams"),
    msg!(AlternateStreams, "Alternate Streams"),
    msg!(AlternateStreamsSize, "Alternate Streams Size"),
    msg!(VirtualSize, "Virtual Size"),
    msg!(UnpackSize, "Unpack Size"),
    msg!(TotalPhysicalSize, "Total Physical Size"),
    msg!(VolumeIndex, "Volume Index"),
    msg!(SubType, "SubType"),
    msg!(ShortComment, "Short Comment"),
    msg!(CodePage, "Code Page"),
    msg!(IsNotArchiveType, "Is not archive type"),
    msg!(PhysicalSizeCanTBe, "Physical Size can't be detected"),
    msg!(ZerosTailIsAllowed, "Zeros Tail Is Allowed"),
    msg!(TailSize, "Tail Size"),
    msg!(EmbeddedStubSize, "Embedded Stub Size"),
    msg!(Link, "Link"),
    msg!(HardLink, "Hard Link"),
    msg!(INode, "iNode"),
    msg!(StreamId, "Stream ID"),
    msg!(ReadOnly, "Read-only"),
    msg!(OutName, "Out Name"),
    msg!(CopyLink, "Copy Link"),
    msg!(ArcFilename, "Arc FileName"),
    msg!(IsHash, "Is Hash"),
    msg!(MetadataChanged, "Metadata Changed"),
    msg!(UserId, "User ID"),
    msg!(GroupId, "Group ID"),
    msg!(DeviceMajor, "Device Major"),
    msg!(DeviceMinor, "Device Minor"),
    msg!(DevMajor, "Dev Major"),
    msg!(DevMinor, "Dev Minor"),
];

/// The ids arclite writes as sizes (`format_size_prop`).
const SIZES: [u32; 15] = [7, 8, 18, 44, 45, 52, 56, 57, 58, 76, 77, 78, 79, 87, 88];

/// How arclite writes a property's value when it has a function of its own for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Size,
    Time,
    Crc,
    Attributes,
    Mode,
    /// By the value's type (`format_str_prop`, `format_uint_prop`, ...).
    Plain,
}

fn shape(id: u32) -> Shape {
    match id {
        prop::ATTRIBUTES => Shape::Attributes,
        prop::CREATED | prop::ACCESSED | prop::MODIFIED => Shape::Time,
        prop::CRC => Shape::Crc,
        prop::POSIX_ATTRIBUTES => Shape::Mode,
        id if SIZES.contains(&id) => Shape::Size,
        _ => Shape::Plain,
    }
}

/// arclite's name of the property `id` (`find_prop_info`), else the format's own name for it, else its
/// number.
pub fn name(id: u32, own: Option<&str>) -> String {
    let known = (id.checked_sub(prop::PATH)).and_then(|at| NAMES.get(usize::try_from(at).ok()?));
    match (known, own) {
        (Some(name), _) => (*name).to_string(),
        (None, Some(own)) => own.to_string(),
        (None, None) => id.to_string(),
    }
}

/// arclite's text of the value of the property `id`: its own function's when it has one, else by the
/// value's type (a text's line breaks as spaces, "Yes" / "No", the number, the time); empty when none.
pub fn value_text(id: u32, value: &Prop) -> String {
    match (shape(id), value) {
        (Shape::Size, value) => value.number().map_or_else(String::new, size_text),
        (Shape::Time, Prop::Time(ticks)) | (Shape::Plain, Prop::Time(ticks)) => time_text(*ticks),
        (Shape::Crc, Prop::U32(crc)) => format!("{crc:08X}"),
        (Shape::Crc, Prop::U64(crc)) => format!("{crc:016X}"),
        (Shape::Attributes, Prop::U32(raw)) => attributes_text(*raw),
        (Shape::Mode, Prop::U32(mode)) => posix_text(*mode),
        (Shape::Plain, Prop::Text(text)) => text.replace(['\r', '\n'], " "),
        (Shape::Plain, Prop::Bool(on)) => (if *on {
            msg!(Yes, "Yes")
        } else {
            msg!(No, "No")
        })
        .to_string(),
        (Shape::Plain, Prop::U32(value)) => value.to_string(),
        (Shape::Plain, Prop::U64(value)) => value.to_string(),
        (Shape::Plain, Prop::I64(value)) => value.to_string(),
        _ => String::new(),
    }
}

/// A `FILETIME` as arclite's `format_filetime_prop` writes it: the user's short date and time, local.
fn time_text(ticks: u64) -> String {
    let local = i64::try_from(ticks)
        .ok()
        .and_then(nc_plugin_sdk::system::local_time);
    local.map_or_else(String::new, |local| {
        format!("{} {}", local.date, local.time)
    })
}

/// arclite's `get_attr_list`: every item property the format has, in its order, named and written as
/// arclite does (an empty value too).
pub fn item_properties(archive: &Archive, index: u32) -> Vec<(String, String)> {
    (archive.properties().iter())
        .map(|info| {
            let value = archive.property(index, info.id);
            (
                name(info.id, info.name.as_deref()),
                value_text(info.id, &value),
            )
        })
        .collect()
}

/// arclite's `load_arc_attr`: the path, the archive's properties with a value, the compression ratio and
/// the sizes (when every file tells its own), the files and the folders counted (`items` the archive's,
/// not the folders only implied).
pub fn info_lines(path: &str, archive: &Archive, items: &[Item], file_size: u64) -> Vec<InfoLine> {
    let line = |text: String, data: String| InfoLine {
        text,
        data,
        ..InfoLine::default()
    };
    let mut lines = vec![line(name(prop::PATH, None), path.to_string())];
    for info in archive.archive_properties() {
        let value = value_text(info.id, &archive.archive_property(info.id));
        if !value.is_empty() {
            lines.push(line(name(info.id, info.name.as_deref()), value));
        }
    }
    let files: Vec<u32> = (0..archive.count())
        .filter(|&index| !items.get(index as usize).is_some_and(|item| item.is_dir))
        .collect();
    let sum = |id: u32| -> Option<u64> {
        (files.iter()).try_fold(0u64, |total, &index| {
            Some(total.saturating_add(archive.property(index, id).number()?))
        })
    };
    if let Some(total) = sum(prop::SIZE) {
        lines.push(line(
            msg!(CompressionRatio, "Compression ratio").to_string(),
            format!("{}%", ratio(file_size, total)),
        ));
        lines.push(line(
            msg!(DataSize, "Data size").to_string(),
            size_text(total),
        ));
    }
    if let Some(packed) = sum(prop::PACKED_SIZE) {
        lines.push(line(
            msg!(PackedSize2, "Packed size").to_string(),
            size_text(packed),
        ));
    }
    lines.push(line(
        msg!(FileCount, "File count").to_string(),
        files.len().to_string(),
    ));
    let folders = (archive.count() as usize).saturating_sub(files.len());
    lines.push(line(
        msg!(DirectoryCount, "Directory count").to_string(),
        folders.to_string(),
    ));
    lines
}

/// The archive's size to its data's in percent, rounded, at most 100 (an empty one 100).
fn ratio(archive: u64, data: u64) -> u64 {
    if data == 0 {
        return 100;
    }
    let percent = (u128::from(archive) * 200 + u128::from(data)) / (u128::from(data) * 2);
    u64::try_from(percent).unwrap_or(u64::MAX).min(100)
}

#[cfg(test)]
#[path = "props_tests.rs"]
mod tests;
