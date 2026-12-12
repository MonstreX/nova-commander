//! The drive menu's columns as the settings file keeps them (`driveMenu.show`): the ids of the columns
//! shown.

use crate::vfs::local::DriveColumns;

/// The columns as the settings file keeps them.
pub fn column_ids(columns: &DriveColumns) -> Vec<String> {
    COLUMN_IDS
        .iter()
        .filter(|(_, get)| get(columns))
        .map(|(id, _)| (*id).to_string())
        .collect()
}

pub fn columns_from_ids(ids: &[String]) -> DriveColumns {
    let on = |id: &str| ids.iter().any(|saved| saved == id);
    DriveColumns {
        kind: on("type"),
        associated_path: on("path"),
        label: on("label"),
        shell_name: on("shellName"),
        file_system: on("fileSystem"),
        size: on("size"),
        size_float: on("sizeFloat"),
        removable: on("removable"),
        cd: on("cd"),
        network: on("network"),
        plugins: on("plugins"),
        sort_plugins_by_hotkey: on("sortPluginsByHotkey"),
        virtual_disks: on("virtual"),
        unmounted: on("unmounted"),
    }
}

type ColumnGetter = fn(&DriveColumns) -> bool;

const COLUMN_IDS: [(&str, ColumnGetter); 14] = [
    ("type", |c| c.kind),
    ("path", |c| c.associated_path),
    ("label", |c| c.label),
    ("shellName", |c| c.shell_name),
    ("fileSystem", |c| c.file_system),
    ("size", |c| c.size),
    ("sizeFloat", |c| c.size_float),
    ("removable", |c| c.removable),
    ("cd", |c| c.cd),
    ("network", |c| c.network),
    ("plugins", |c| c.plugins),
    ("sortPluginsByHotkey", |c| c.sort_plugins_by_hotkey),
    ("virtual", |c| c.virtual_disks),
    ("unmounted", |c| c.unmounted),
];
