//! FAR's files highlighting and sort groups (`far/hilight.cpp`, `Highlight` in its settings): four lists
//! in FAR's order (the first groups, the upper and the lower sort groups, the last groups), each group a
//! filter's conditions with the colours of its four states (normal, selected, under the cursor, selected
//! under the cursor) for the name and for its mark, the mark, and whether the groups after it are
//! looked at too. A colour is written as the theme files write one: `lightgreen` (the text only),
//! `lightgreen on blue`, `on blue` (the background only); empty is FAR's transparent: the panel's own.

use serde::{Deserialize, Serialize};

use super::Filter;

/// The colours of a group: each state's name and mark.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HighlightColors {
    pub normal: String,
    pub selected: String,
    pub cursor: String,
    pub selected_cursor: String,
    pub mark_normal: String,
    pub mark_selected: String,
    pub mark_cursor: String,
    pub mark_selected_cursor: String,
}

/// One group (FAR's `FileFilterParams` with its `highlight::element`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HighlightGroup {
    /// The conditions; its marks of the filters' areas are not used.
    pub filter: Filter,
    pub colors: HighlightColors,
    /// FAR's mark character(s) before the name.
    pub mark: String,
    /// FAR's "Inherit": the mark of a group before this one stays.
    pub mark_inherit: bool,
    /// FAR's "Continue processing": the groups after it are looked at too.
    pub continue_processing: bool,
}

impl Default for HighlightGroup {
    /// FAR's `highlight::element`: no colours, no mark, the mark inherited.
    fn default() -> Self {
        Self {
            filter: Filter::default(),
            colors: HighlightColors::default(),
            mark: String::new(),
            mark_inherit: true,
            continue_processing: false,
        }
    }
}

/// The four lists, in FAR's order.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HighlightGroups {
    pub first: Vec<HighlightGroup>,
    /// FAR's upper sort groups: sorted before the rest, the first one first.
    pub upper: Vec<HighlightGroup>,
    /// FAR's lower sort groups: sorted after the rest.
    pub lower: Vec<HighlightGroup>,
    pub last: Vec<HighlightGroup>,
}

/// Windows' `FILE_ATTRIBUTE_*` bits of FAR's default groups.
const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const DIRECTORY: u32 = 0x10;

impl HighlightGroups {
    /// The groups a first start has: FAR's on Windows, far2l's on Unix.
    pub fn defaults() -> Self {
        if crate::platform::files::WINDOWS_ATTRIBUTES {
            Self::far_defaults()
        } else {
            Self::far2l_defaults()
        }
    }

    /// far2l's `SetHighlighting` (`hilight.cpp`'s `StdHighlightData`, review of the Linux implementation
    /// D3): broken links `!`, links to folders `~` and to files `@`, the devices `-` `+` `|` `=`, files
    /// one may run `*` (the groups after looked at too), hidden ones, folders `/`, `..`, then the groups
    /// of masks by colour (its true colours as written, `0xBBGGRR` there); its disabled ones left out.
    pub fn far2l_defaults() -> Self {
        use crate::platform::files::{
            BROKEN, DEVICE_BLOCK, DEVICE_CHAR, DEVICE_FIFO, DEVICE_SOCK, EXECUTABLE,
        };
        const LINK: u32 = 0x400;
        let group =
            |mask: &str, (set, clear): (u32, u32), (normal, cursor): (&str, &str), mark: &str| {
                HighlightGroup {
                    filter: Filter {
                        use_mask: !mask.is_empty(),
                        mask: if mask.is_empty() { "*" } else { mask }.to_string(),
                        use_attributes: set != 0 || clear != 0,
                        attributes_set: set,
                        attributes_clear: clear,
                        ..Filter::default()
                    },
                    colors: HighlightColors {
                        normal: normal.to_string(),
                        cursor: cursor.to_string(),
                        ..HighlightColors::default()
                    },
                    mark: mark.to_string(),
                    mark_inherit: mark.is_empty(),
                    continue_processing: false,
                }
            };
        let device = |bit: u32, mark: &str| group("", (bit, 0), ("lightblue", "blue"), mark);
        let mut executable = group("", (EXECUTABLE, DIRECTORY), ("green", "green"), "*");
        executable.continue_processing = true;
        let mut system = group("", (SYSTEM, 0), ("cyan", "darkgray"), "\u{263C}");
        system.continue_processing = true;
        let files = |mask: &str, colors: (&str, &str)| group(mask, (0, DIRECTORY), colors, "");
        Self {
            first: vec![
                group("", (BROKEN, 0), ("lightred", "lightred"), "!"),
                group("", (LINK | DIRECTORY, 0), ("white", "white"), "~"),
                group("", (LINK, DIRECTORY), ("lightcyan", "blue"), "@"),
                device(DEVICE_CHAR, "-"),
                device(DEVICE_BLOCK, "+"),
                device(DEVICE_FIFO, "|"),
                device(DEVICE_SOCK, "="),
                group("", (EXECUTABLE | LINK, 0), ("green", "green"), ""),
                executable,
                group("", (HIDDEN, DIRECTORY), ("cyan", "darkgray"), ""),
                group("", (HIDDEN | DIRECTORY, 0), ("cyan", "darkgray"), "/"),
                group("*|..", (DIRECTORY, 0), ("white", "white"), "/"),
                group("..", (DIRECTORY, 0), ("", ""), "/"),
                system,
                files("<exec>", ("lightgreen", "lightgreen")),
                files("<shared>", ("#00b800", "#005500")),
                files("<src>", ("#acbcff", "#000c8f")),
                files("<pic>", ("#aeff00", "#2e4300")),
                files("<3d>", ("#aeff00", "#2e4300")),
                files("<arc>", ("lightmagenta", "lightmagenta")),
                files("<temp>", ("brown", "brown")),
                files("<video>", ("#ffb830", "#676700")),
                files("<doc>", ("#cccccc", "#767676")),
            ],
            ..Self::default()
        }
    }

    /// FAR's `SetHighlighting`: hidden, system, folders, `<exec>`, `<arc>`, `<temp>`, each with its
    /// name colour normal and under the cursor, the rest transparent, the mark inherited.
    pub fn far_defaults() -> Self {
        let group = |mask: &str, attributes: u32, normal: &str, cursor: &str| HighlightGroup {
            filter: Filter {
                use_mask: !mask.is_empty(),
                mask: if mask.is_empty() { "*" } else { mask }.to_string(),
                use_attributes: attributes != 0,
                attributes_set: attributes,
                ..Filter::default()
            },
            colors: HighlightColors {
                normal: normal.to_string(),
                cursor: cursor.to_string(),
                ..HighlightColors::default()
            },
            mark: String::new(),
            mark_inherit: true,
            continue_processing: false,
        };
        Self {
            first: vec![
                group("", HIDDEN, "cyan", "darkgray"),
                group("", SYSTEM, "cyan", "darkgray"),
                group("", DIRECTORY, "white", "white"),
                group("<exec>", 0, "lightgreen", "lightgreen"),
                group("<arc>", 0, "lightmagenta", "lightmagenta"),
                group("<temp>", 0, "brown", "brown"),
            ],
            ..Self::default()
        }
    }
}
