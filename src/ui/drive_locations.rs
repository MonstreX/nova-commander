//! far2l's location menu lines (`panel.cpp`'s `ChangeDisk` with `Mounts::Enum`): the hot key, the
//! path, a mount's second and third columns from far2l's templates (F9's "Second column", "Third
//! column": by default "used/total", `$U$</$>$T`, and the state with the device, `$S$D`) or what the
//! place is ("Other panel", "Home", "Root"), the columns as wide as their widest text, the path at most
//! 48 cells and the others 24. A mount whose room did not come in time shows none (far2l: zeros).

use super::size_format::{SizeStyle, format_size};
use super::vmenu;
use crate::lang::{Msg, msg};
use crate::platform::locale::NumberFormat;
use crate::vfs::local::{Drive, Location};

/// far2l's `ChangeDriveTitle`.
pub const TITLE: Msg = msg!(DriveLocation, "Location");

const PATH_WIDTH: usize = 48;
const COLUMN_WIDTH: usize = 24;

/// Whether the drives are far2l's places.
pub fn are_locations(drives: &[Drive]) -> bool {
    drives.first().is_some_and(|drive| drive.location.is_some())
}

/// far2l's `FileSizeToStr` with `COLUMN_ECONOMIC | COLUMN_FLOATSIZE | COLUMN_SHOWBYTESINDEX`: "12.3G".
fn size(bytes: u64, numbers: NumberFormat) -> String {
    let style = SizeStyle {
        float: true,
        compact: true,
        show_unit: true,
        ..SizeStyle::default()
    };
    format_size(bytes, 0, false, style, numbers)
        .trim()
        .to_string()
}

/// far2l's `ExpandMountpointInfo`: `$S` the state, `$T` total, `$A` free for the user, `$F` free, `$U`
/// used, `$a` `$f` `$u` their percents ("NA" without a total), `$N` the file system, `$D` the device; `$<`
/// and `$>` stay for [`align`]. One pass: nothing a value holds is read as a template.
fn expand(template: &str, drive: &Drive, place: &Location, numbers: NumberFormat) -> String {
    let (total, free) = drive.size.unwrap_or((0, 0));
    let available = place.available.unwrap_or(0);
    let room = |bytes: u64| match drive.size {
        Some(_) => size(bytes, numbers),
        None => String::new(),
    };
    let percent = |part: u64| match total {
        0 => msg!(DriveNa, "NA").to_string(),
        _ => (u128::from(part) * 100 / u128::from(total)).to_string(),
    };
    let used = total.saturating_sub(free);
    let mut text = String::new();
    let mut chars = template.chars();
    while let Some(ch) = chars.next() {
        if ch != '$' {
            text.push(ch);
            continue;
        }
        let Some(key) = chars.next() else {
            text.push('$');
            break;
        };
        match key {
            'S' => text.push(place.state),
            'T' => text.push_str(&room(total)),
            'A' => text.push_str(&room(available)),
            'F' => text.push_str(&room(free)),
            'U' => text.push_str(&room(used)),
            'a' => text.push_str(&percent(available)),
            'f' => text.push_str(&percent(free)),
            'u' => text.push_str(&percent(used)),
            'N' => text.push_str(drive.file_system.as_deref().unwrap_or_default()),
            'D' => text.push_str(&place.device),
            other => {
                text.push('$');
                text.push(other);
            }
        }
    }
    text
}

/// far2l's `Aligner`'s word: letters, digits, `.` and `,`.
fn in_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '.' || ch == ','
}

/// The markers of `text` from its end (far2l's order): each one's place and the length of the word
/// it aligns, the one after `$>` or before `$<`.
fn markers(text: &[char]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for at in (0..text.len().saturating_sub(1)).rev() {
        if text[at] != '$' || !matches!(text[at + 1], '<' | '>') {
            continue;
        }
        let word = match text[at + 1] {
            '>' => text[at + 2..].iter().take_while(|ch| in_word(**ch)).count(),
            _ => text[..at]
                .iter()
                .rev()
                .take_while(|ch| in_word(**ch))
                .count(),
        };
        found.push((at, word));
    }
    found
}

/// far2l's `Aligner`: each marker becomes as many spaces as its word is shorter than the longest at
/// that marker in any of `texts`.
fn align(texts: &mut [String]) {
    let mut longest: Vec<usize> = Vec::new();
    for text in texts.iter() {
        let chars: Vec<char> = text.chars().collect();
        for (at, (_, word)) in markers(&chars).into_iter().enumerate() {
            match longest.get_mut(at) {
                Some(most) => *most = (*most).max(word),
                None => longest.push(word),
            }
        }
    }
    for text in texts.iter_mut() {
        let mut chars: Vec<char> = text.chars().collect();
        for (at, (place, word)) in markers(&chars).into_iter().enumerate() {
            let pad = longest.get(at).map_or(0, |most| most.saturating_sub(word));
            chars.splice(place..place + 2, std::iter::repeat_n(' ', pad));
        }
        *text = chars.into_iter().collect();
    }
}

/// The second and third columns: a mount's templates expanded and aligned among the mounts, a
/// favourite's as written, a place's note.
fn columns(drives: &[Drive], numbers: NumberFormat) -> (Vec<String>, Vec<String>) {
    let mut second = Vec::with_capacity(drives.len());
    let mut third = Vec::with_capacity(drives.len());
    let mut mounts = Vec::new();
    for (at, drive) in drives.iter().enumerate() {
        let place = drive.location.as_ref();
        match (place, written(drive)) {
            (_, Some((column2, column3))) => {
                second.push(column2.clone());
                third.push(column3.clone());
            }
            (
                Some(
                    place @ Location {
                        columns: Some((column2, column3)),
                        ..
                    },
                ),
                None,
            ) => {
                second.push(roomless(expand(column2, drive, place, numbers), drive));
                third.push(roomless(expand(column3, drive, place, numbers), drive));
                mounts.push(at);
            }
            (place, None) => {
                second.push(String::new());
                third.push(
                    note_text(place.and_then(|place| place.note).unwrap_or_default()).to_string(),
                );
            }
        }
    }
    for column in [&mut second, &mut third] {
        let mut shown: Vec<String> = mounts.iter().map(|&at| column[at].clone()).collect();
        align(&mut shown);
        for (&at, text) in mounts.iter().zip(shown) {
            column[at] = text;
        }
    }
    (second, third)
}

/// A place's note in the language chosen (the drives keep it in English, as its hot key's name).
fn note_text(note: &'static str) -> &'static str {
    match note {
        "Other panel" => msg!(DriveOtherPanel, "Other panel").text(),
        "Home" => msg!(DriveHome, "Home").text(),
        "Root" => msg!(DriveRoot, "Root").text(),
        _ => note,
    }
}

/// A mount whose room did not come in time: a column of its room only (`/` and spaces left) shows
/// nothing, where far2l shows zeros.
fn roomless(text: String, drive: &Drive) -> String {
    let left = text.replace("$<", "").replace("$>", "");
    match drive.size.is_none() && !left.chars().any(char::is_alphanumeric) {
        true => String::new(),
        false => text,
    }
}

/// The places' lines, `&` before each hot key.
pub fn lines(drives: &[Drive], numbers: NumberFormat) -> Vec<String> {
    let (room_texts, notes) = columns(drives, numbers);
    let width =
        |texts: &mut dyn Iterator<Item = usize>, most: usize| texts.max().unwrap_or(0).min(most);
    let path_width = width(
        &mut drives.iter().map(|drive| drive.root.chars().count()),
        PATH_WIDTH,
    );
    let room_width = width(
        &mut room_texts.iter().map(|text| text.chars().count()),
        COLUMN_WIDTH,
    );
    let note_width = width(
        &mut notes.iter().map(|text| text.chars().count()),
        COLUMN_WIDTH,
    );
    (drives.iter().zip(room_texts.iter().zip(&notes)))
        .map(|(drive, (room, note))| {
            // A favourite's separator: its title, drawn on the line.
            if drive.is_separator() {
                return note.clone();
            }
            let hotkey = drive.location.as_ref().and_then(|place| place.hotkey);
            let mut line = match hotkey {
                Some('&') => "&&& ".to_string(),
                Some(key) => format!("&{key} "),
                // As wide as `&x ` shows.
                None => "  ".to_string(),
            };
            line.push_str(&vmenu::escape_ampersands(&fit(&drive.root, path_width)));
            if room_width > 0 {
                line.push_str(&format!(" │ {:>room_width$}", fit(room, room_width)));
            }
            let note = vmenu::escape_ampersands(&fit(note, note_width));
            line.push_str(&format!(" │ {note}"));
            line
        })
        .collect()
}

/// A favourite's second and third columns (far2l's `favorites` file).
fn written(drive: &Drive) -> Option<&(String, String)> {
    drive.location.as_ref()?.written.as_ref()
}

/// `text` in `width` cells, padded, or cut in the middle with `…` (far2l's `FixedSizeStr`).
fn fit(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count <= width {
        return format!("{text:<width$}");
    }
    crate::app::text_cut::truncate_center(text, width)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::volumes::DriveKind;

    const NUMBERS: NumberFormat = NumberFormat {
        thousands_separator: ',',
        decimal_separator: '.',
    };
    const GIB: u64 = 1 << 30;

    fn place(root: &str, hotkey: Option<char>, note: Option<&'static str>) -> Drive {
        Drive {
            root: root.to_string(),
            letter: None,
            kind: DriveKind::Fixed,
            disconnected: false,
            subst: None,
            image: None,
            drive_type: None,
            label: None,
            file_system: None,
            size: None,
            associated_path: None,
            volume_read: false,
            location: Some(Location {
                hotkey,
                note,
                device: String::new(),
                state: ' ',
                written: None,
                columns: None,
                available: None,
            }),
        }
    }

    fn mount(root: &str, device: &str, state: char, size: Option<(u64, u64)>) -> Drive {
        let mut drive = place(root, (root == "/").then_some('/'), None);
        drive.size = size;
        drive.file_system = Some("ext4".to_string());
        if let Some(place) = &mut drive.location {
            place.device = device.to_string();
            place.state = state;
            place.columns = Some(("$U$</$>$T".to_string(), "$S$D".to_string()));
            place.available = size.map(|(_, free)| free / 2);
        }
        drive
    }

    fn with_columns(mut drive: Drive, column2: &str, column3: &str) -> Drive {
        if let Some(place) = &mut drive.location {
            place.columns = Some((column2.to_string(), column3.to_string()));
        }
        drive
    }

    /// far2l's other fields and percents; a value is never read as a template; `$<` aligns the word
    /// before it, `$>` the one after.
    #[test]
    fn a_mount_s_templates_expand_as_far2l_s() {
        let disk = mount("/data", "$T-dev", '!', Some((200 * GIB, 50 * GIB)));
        let shown = with_columns(disk, "$A|$F|$a|$f|$u", "$S$N $D $$x$Q$");
        let gone = with_columns(mount("/gone", "nfs", '?', None), "$u $T|", "$S");
        let lines = lines(&[shown, gone], NUMBERS);
        assert!(lines[0].contains("25.0G|50.0G|12|25|75"), "{}", lines[0]);
        assert!(lines[0].contains("!ext4 $T-dev $$x$Q$"), "{}", lines[0]);
        assert!(lines[1].contains("NA |"), "no room: {}", lines[1]);
        let mut texts = ["1G$</$>100G".to_string(), "12.3G$</$>2G".to_string()];
        align(&mut texts);
        assert_eq!(texts, ["1G   /100G", "12.3G/  2G"]);
    }

    #[test]
    fn places_show_as_far2ls_with_their_hot_keys_rooms_and_devices() {
        let places = [
            place("/home/me/work", Some('-'), Some("Other panel")),
            place("/home/me", Some('~'), Some("Home")),
            mount("/", "/dev/sda1", ' ', Some((100 * GIB, 40 * GIB))),
            mount("/media/usb", "/dev/sdb1", '!', Some((2 * GIB, GIB))),
            mount("/mnt/gone", "server:/x", '?', None),
        ];
        let lines = lines(&places, NUMBERS);
        assert_eq!(
            lines,
            [
                "&- /home/me/work │             │ Other panel",
                "&~ /home/me      │             │ Home       ",
                "&/ /             │ 60.0G/ 100G │  /dev/sda1 ",
                "  /media/usb    │ 1.00G/2.00G │ !/dev/sdb1 ",
                "  /mnt/gone     │             │ ?server:/x ",
            ]
        );
        assert!(are_locations(&places));
    }

    #[test]
    fn favourites_show_their_columns_and_a_separator_its_title() {
        let favorite = |root: &str, column2: &str, column3: &str| {
            let mut drive = place(root, None, None);
            if let Some(place) = &mut drive.location {
                place.written = Some((column2.to_string(), column3.to_string()));
            }
            drive
        };
        let places = [
            place("/home/me", Some('~'), Some("Home")),
            favorite("/srv", "web", "Server"),
            favorite("-", "", "Disks"),
        ];
        assert_eq!(
            lines(&places, NUMBERS),
            [
                "&~ /home/me │     │ Home  ",
                "  /srv     │ web │ Server",
                "Disks",
            ]
        );
    }
}
