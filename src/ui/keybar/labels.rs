//! The key bar's labels as FAR names them (`far/farlang.templ.m4`: `MF1`, `MShiftF1`, `MViewF1`,
//! `MEditF1`, `MQViewF1`...), through `msg!` (ADR-0033); the program's "Find folder" keys its own.

use crate::lang::{Msg, msg};

/// Twelve labels as written in the code, their texts taken where the bar is drawn.
pub(super) type Table = [Msg; 12];

/// A key without a label.
pub(super) const NONE: Msg = Msg::new("", "");

/// FAR's viewer keys (`MViewF1`...).
pub(super) const VIEWER: Table = [
    msg!(ViewF1, "Help"),
    msg!(ViewF2, "Wrap"),
    msg!(ViewF3, "Quit"),
    msg!(ViewF4, "Hex"),
    NONE,
    msg!(ViewF6, "Edit"),
    msg!(ViewF7, "Search"),
    msg!(ViewF8, "ANSI"),
    NONE,
    msg!(ViewF10, "Quit"),
    msg!(ViewF11, "Plugins"),
    msg!(ViewF12, "Screen"),
];

pub(super) const VIEWER_SHIFT: Table = [
    NONE,
    msg!(ViewShiftF2, "WWrap"),
    NONE,
    msg!(ViewShiftF4, "Mode"),
    NONE,
    NONE,
    msg!(ViewShiftF7, "Next"),
    msg!(ViewShiftF8, "CodePg"),
    NONE,
    NONE,
    NONE,
    NONE,
];

pub(super) const VIEWER_ALT: Table = [
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    msg!(ViewAltF7, "Prev"),
    msg!(ViewAltF8, "Goto"),
    msg!(ViewAltF9, "Video"),
    NONE,
    msg!(ViewAltF11, "ViewHs"),
    NONE,
];

pub(super) const VIEWER_CTRL: Table = [
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    msg!(ViewCtrlF10, "GoFile"),
    NONE,
    NONE,
];

pub(super) const VIEWER_ALT_SHIFT: Table = [
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    msg!(ViewAltShiftF9, "Config"),
    NONE,
    NONE,
    NONE,
];

/// FAR's "Find folder" keys.
pub(super) const FOLDER_TREE: Table = [
    msg!(FolderTreeF1, "Help"),
    msg!(FolderTreeF2, "Rescan"),
    NONE,
    NONE,
    msg!(FolderTreeF5, "Zoom"),
    NONE,
    NONE,
    NONE,
    NONE,
    msg!(FolderTreeF10, "Quit"),
    NONE,
    NONE,
];

/// FAR's help keys (`MHelpF1`...).
pub(super) const HELP: Table = [
    msg!(HelpF1, "Help"),
    NONE,
    NONE,
    NONE,
    msg!(HelpF5, "Zoom"),
    NONE,
    msg!(HelpF7, "Search"),
    NONE,
    NONE,
    msg!(HelpF10, "Quit"),
    NONE,
    NONE,
];

pub(super) const HELP_SHIFT: Table = [
    msg!(HelpShiftF1, "Index"),
    msg!(HelpShiftF2, "Plugin"),
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
];

pub(super) const HELP_ALT: Table = [
    msg!(HelpAltF1, "Prev"),
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    msg!(HelpAltF9, "Video"),
    NONE,
    NONE,
    NONE,
];

/// FAR's editor keys (`MEditF1`...).
pub(super) const EDITOR: Table = [
    msg!(EditF1, "Help"),
    msg!(EditF2, "Save"),
    NONE,
    msg!(EditF4, "Quit"),
    NONE,
    msg!(EditF6, "View"),
    msg!(EditF7, "Search"),
    msg!(EditF8, "ANSI"),
    NONE,
    msg!(EditF10, "Quit"),
    msg!(EditF11, "Plugin"),
    msg!(EditF12, "Screen"),
];

pub(super) const EDITOR_SHIFT: Table = [
    NONE,
    msg!(EditShiftF2, "SaveAs"),
    NONE,
    msg!(EditShiftF4, "Edit…"),
    NONE,
    NONE,
    msg!(EditShiftF7, "Next"),
    msg!(EditShiftF8, "CodePg"),
    NONE,
    msg!(EditShiftF10, "SaveQ"),
    NONE,
    NONE,
];

pub(super) const EDITOR_ALT: Table = [
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    msg!(EditAltF7, "Prev"),
    msg!(EditAltF8, "Goto"),
    msg!(EditAltF9, "Video"),
    NONE,
    msg!(EditAltF11, "ViewHs"),
    NONE,
];

pub(super) const EDITOR_CTRL: Table = [
    NONE,
    NONE,
    msg!(EditCtrlF3, "LineNum"),
    NONE,
    NONE,
    NONE,
    msg!(EditCtrlF7, "Replac"),
    NONE,
    NONE,
    msg!(EditCtrlF10, "GoFile"),
    NONE,
    NONE,
];

/// File panels, nothing held.
pub(super) const PANELS: Table = [
    msg!(F1, "Help"),
    msg!(F2, "UserMn"),
    msg!(F3, "View"),
    msg!(F4, "Edit"),
    msg!(F5, "Copy"),
    msg!(F6, "RenMov"),
    msg!(F7, "MkFold"),
    msg!(F8, "Delete"),
    msg!(F9, "ConfMn"),
    msg!(F10, "Quit"),
    msg!(F11, "Plugin"),
    msg!(F12, "Screen"),
];

pub(super) const PANELS_SHIFT: Table = [
    msg!(ShiftF1, "Add"),
    msg!(ShiftF2, "Extrct"),
    msg!(ShiftF3, "ArcCmd"),
    msg!(ShiftF4, "Edit…"),
    msg!(ShiftF5, "Copy"),
    msg!(ShiftF6, "Rename"),
    NONE,
    msg!(ShiftF8, "Delete"),
    msg!(ShiftF9, "Save"),
    msg!(ShiftF10, "Last"),
    msg!(ShiftF11, "Group"),
    msg!(ShiftF12, "SelUp"),
];

pub(super) const PANELS_ALT: Table = [
    msg!(AltF1, "Left"),
    msg!(AltF2, "Right"),
    msg!(AltF3, "View…"),
    msg!(AltF4, "Edit…"),
    NONE,
    msg!(AltF6, "MkLink"),
    msg!(AltF7, "Find"),
    msg!(AltF8, "Histry"),
    msg!(AltF9, "Video"),
    msg!(AltF10, "Tree"),
    msg!(AltF11, "ViewHs"),
    msg!(AltF12, "FoldHs"),
];

pub(super) const PANELS_CTRL: Table = [
    msg!(CtrlF1, "Left"),
    msg!(CtrlF2, "Right"),
    msg!(CtrlF3, "Name"),
    msg!(CtrlF4, "Extens"),
    msg!(CtrlF5, "Write"),
    msg!(CtrlF6, "Size"),
    msg!(CtrlF7, "Unsort"),
    msg!(CtrlF8, "Creatn"),
    msg!(CtrlF9, "Access"),
    msg!(CtrlF10, "Descr"),
    NONE,
    msg!(CtrlF12, "Sort"),
];

pub(super) const PANELS_CTRL_SHIFT: Table = [
    NONE,
    NONE,
    msg!(CtrlShiftF3, "View"),
    msg!(CtrlShiftF4, "Edit"),
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
];

pub(super) const PANELS_ALT_SHIFT: Table = [
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    msg!(AltShiftF9, "ConfPl"),
    NONE,
    NONE,
    NONE,
];

/// FAR's quick view keys (`MQViewF1`...).
pub(super) const QUICK_VIEW: Table = [
    msg!(QViewF1, "Help"),
    msg!(QViewF2, "Wrap"),
    msg!(QViewF3, "View"),
    msg!(QViewF4, "Hex"),
    NONE,
    NONE,
    msg!(QViewF7, "Search"),
    msg!(QViewF8, "ANSI"),
    msg!(QViewF9, "ConfMn"),
    msg!(QViewF10, "Quit"),
    msg!(QViewF11, "Plugin"),
    msg!(QViewF12, "Screen"),
];

pub(super) const QUICK_VIEW_SHIFT: Table = [
    NONE,
    msg!(QViewShiftF2, "WWrap"),
    NONE,
    NONE,
    NONE,
    NONE,
    msg!(QViewShiftF7, "Next"),
    msg!(QViewShiftF8, "CodePg"),
    msg!(QViewShiftF9, "Save"),
    msg!(QViewShiftF10, "Last"),
    NONE,
    NONE,
];

pub(super) const QUICK_VIEW_ALT: Table = [
    msg!(QViewAltF1, "Left"),
    msg!(QViewAltF2, "Right"),
    NONE,
    NONE,
    NONE,
    NONE,
    msg!(QViewAltF7, "Find"),
    msg!(QViewAltF8, "Goto"),
    msg!(QViewAltF9, "Video"),
    msg!(QViewAltF10, "Tree"),
    msg!(QViewAltF11, "ViewHs"),
    msg!(QViewAltF12, "FoldHs"),
];

pub(super) const QUICK_VIEW_CTRL: Table = [
    msg!(QViewCtrlF1, "Left"),
    msg!(QViewCtrlF2, "Right"),
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
    NONE,
];
