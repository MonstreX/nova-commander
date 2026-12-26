//! Switches of the panels kept apart from the rest of the settings (flat keys as the others): FAR's
//! `Panel.CtrlFRule`, `PgUpChangeDisk`, `ShowPanelScrollbar` and what each side shows (`Panel.*.Type`).

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelSwitches {
    /// FAR's `Panel.CtrlFRule` (no dialog): Ctrl+F and the full names take the mode's cases.
    #[serde(rename = "panels.ctrlFRule")]
    pub ctrl_f_rule: bool,
    /// FAR's `PgUpChangeDisk`: "Use Ctrl+PgUp to change drive" (Interface settings), 0 off, 1 on, 2 (its
    /// third state) a network drive's share in the network plugin first; `true` and `false` read as 1
    /// and 0 (the settings before P6.6c).
    #[serde(
        rename = "interface.ctrlPgUpChangesDrive",
        deserialize_with = "pg_up_change_disk"
    )]
    pub ctrl_pg_up_changes_drive: u8,
    /// FAR's `ShowPanelScrollbar`: "Show scrollbar" (Panel settings), off by default.
    #[serde(rename = "panels.scrollbar")]
    pub panel_scrollbar: bool,
    /// The program's own "Show an arrow after link names" (Panel settings; not in FAR), off by default.
    #[serde(rename = "panels.linkArrows")]
    pub link_arrows: bool,
    /// FAR's `Panel.Left.Type` / `Panel.Right.Type`: files | tree | info | quickView.
    #[serde(rename = "panels.leftType")]
    pub left_type: String,
    #[serde(rename = "panels.rightType")]
    pub right_type: String,
}

impl Default for PanelSwitches {
    fn default() -> Self {
        Self {
            ctrl_f_rule: false,
            ctrl_pg_up_changes_drive: 1,
            panel_scrollbar: false,
            link_arrows: false,
            left_type: "files".to_string(),
            right_type: "files".to_string(),
        }
    }
}

/// FAR's Panel settings for the panels' look and their lists (`config.cpp`, `filelist.cpp`), its
/// defaults; FAR's `DetailedJunction` is not taken (far-parity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelLayout {
    /// FAR's `SortFolderExt`: "Sort folder names by extension"; off, folders sort by their whole name.
    #[serde(rename = "panels.sortFolderExt")]
    pub sort_folder_ext: bool,
    /// FAR's `ShowColumnTitles`: "Show column titles".
    #[serde(rename = "panels.columnTitles")]
    pub column_titles: bool,
    /// FAR's `ShowPanelStatus`: "Show status line" (with its separator).
    #[serde(rename = "panels.statusLine")]
    pub status_line: bool,
    /// FAR's `ShowPanelTotals`: "Show files total information" on the bottom frame.
    #[serde(rename = "panels.totalInfo")]
    pub total_info: bool,
    /// FAR's `ShowPanelFree`: "Show free size" on the bottom frame.
    #[serde(rename = "panels.freeInfo")]
    pub free_info: bool,
    /// FAR's `ShowScreensNumber`: "Show background screens number" in the left panel's corner; 0 off, 1
    /// the viewers and editors, 2 (its third state) the dialogs too.
    #[serde(rename = "panels.screensNumber")]
    pub screens_number: u8,
    /// FAR's `ShowSortMode`: "Show sort mode letter".
    #[serde(rename = "panels.sortModeLetter")]
    pub sort_mode_letter: bool,
    /// FAR's `ShowDotsInRoot`: "Show \"..\" in root folders".
    #[serde(rename = "panels.dotsInRoot")]
    pub dots_in_root: bool,
}

impl Default for PanelLayout {
    fn default() -> Self {
        Self {
            sort_folder_ext: false,
            column_titles: true,
            status_line: true,
            total_info: true,
            free_info: false,
            screens_number: 1,
            sort_mode_letter: true,
            dots_in_root: false,
        }
    }
}

impl PanelLayout {
    /// The rows of a file panel besides its entries: the frames, the titles, the status line and its
    /// separator (FAR's `m_Height`).
    pub fn frame_rows(self) -> u16 {
        2 + u16::from(self.column_titles) + 2 * u16::from(self.status_line)
    }
}

/// `PgUpChangeDisk` as a number (any written by hand, kept within 0 to 2) or as the switch it was.
fn pg_up_change_disk<'de, D: Deserializer<'de>>(given: D) -> Result<u8, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Given {
        Switch(bool),
        Number(f64),
    }
    Ok(match Given::deserialize(given)? {
        Given::Switch(on) => u8::from(on),
        Given::Number(number) if number >= 2.0 => 2,
        Given::Number(number) if number >= 1.0 => 1,
        Given::Number(_) => 0,
    })
}

#[cfg(test)]
mod tests {
    use crate::settings::Settings;

    #[test]
    fn the_switches_are_flat_keys_and_missing_ones_take_fars_defaults() {
        let read: Settings =
            serde_json::from_str(r#"{"panels.scrollbar": true, "panels.rightType": "tree"}"#)
                .unwrap();
        let switches = &read.panel_switches;
        assert!(switches.panel_scrollbar);
        assert!(
            !switches.link_arrows,
            "no arrows after link names by default"
        );
        assert_eq!(switches.ctrl_pg_up_changes_drive, 1, "FAR's default");
        let arrows: Settings = serde_json::from_str(r#"{"panels.linkArrows": true}"#).unwrap();
        assert!(arrows.panel_switches.link_arrows);
        assert_eq!(
            (switches.left_type.as_str(), switches.right_type.as_str()),
            ("files", "tree")
        );
        assert!(
            !read.other.contains_key("panels.scrollbar"),
            "not among the unknown keys"
        );
        let written = serde_json::to_value(&read).unwrap();
        assert_eq!(written["interface.ctrlPgUpChangesDrive"], 1);
    }

    /// FAR's three values of `PgUpChangeDisk`; the switch the settings kept before read as 0 or 1, any
    /// number kept within 0 to 2 (never the whole file refused).
    #[test]
    fn ctrl_pg_up_takes_three_values_and_the_old_switch() {
        let value = |text: &str| {
            let json = format!(r#"{{"interface.ctrlPgUpChangesDrive": {text}}}"#);
            let read: Settings = serde_json::from_str(&json).unwrap();
            read.panel_switches.ctrl_pg_up_changes_drive
        };
        assert_eq!(value("false"), 0);
        assert_eq!(value("true"), 1);
        assert_eq!(value("2"), 2);
        assert_eq!(value("7"), 2);
        assert_eq!(value("300"), 2, "past a byte: still read");
        assert_eq!(value("-1"), 0);
        assert_eq!(value("1.0"), 1);
    }

    #[test]
    fn the_layout_keys_are_flat_and_missing_ones_take_fars_defaults() {
        let read: Settings = serde_json::from_str(
            r#"{"panels.columnTitles": false, "panels.screensNumber": 2, "panels.dotsInRoot": true}"#,
        )
        .unwrap();
        let layout = read.panel_layout;
        assert!(!layout.column_titles);
        assert_eq!(layout.screens_number, 2);
        assert!(layout.dots_in_root);
        assert!(
            layout.status_line && layout.total_info && layout.sort_mode_letter,
            "FAR's defaults: on"
        );
        assert!(
            !layout.free_info && !layout.sort_folder_ext,
            "FAR's defaults: off"
        );
        assert!(
            !read.other.contains_key("panels.columnTitles"),
            "not among the unknown keys"
        );
        let written = serde_json::to_value(&read).unwrap();
        assert_eq!(written["panels.statusLine"], true);
        assert_eq!(written["panels.freeInfo"], false);
        assert_eq!(super::PanelLayout::default().frame_rows(), 5);
        let bare = super::PanelLayout {
            column_titles: false,
            status_line: false,
            ..layout
        };
        assert_eq!(bare.frame_rows(), 2, "the frame alone");
    }
}
