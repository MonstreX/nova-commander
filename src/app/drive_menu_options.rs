//! The drive menu's F9 dialog, FAR's "Change Drive Menu Options" (`ConfigureChangeDriveMode`): a check
//! box per column; OK keeps them and the menu comes back either way.

use super::super::App;
use super::super::command::Side;
use super::super::dialog::{Dialog, FormAction};
use super::super::form::{Control, Form, Item};
use crate::lang::{Msg, msg};
use crate::vfs::local::DriveColumns;

/// The F9 dialog's check boxes: (item index, label, column).
const OPTIONS: [(Msg, u16, Column); 13] = [
    (
        msg!(ChangeDriveShowDiskType, "Show disk &type"),
        5,
        Column::Kind,
    ),
    (
        msg!(ChangeDriveShowLabel, "Show disk &label"),
        5,
        Column::Label,
    ),
    (
        msg!(ChangeDriveShowLabelUseShell, "Use shell na&me"),
        9,
        Column::ShellName,
    ),
    (
        msg!(ChangeDriveShowFileSystem, "Show &file system type"),
        5,
        Column::FileSystem,
    ),
    (msg!(ChangeDriveShowSize, "Show &size"), 5, Column::Size),
    (
        msg!(ChangeDriveShowSizeFloat, "Show si&ze as a decimal fraction"),
        9,
        Column::SizeFloat,
    ),
    (
        msg!(
            ChangeDriveShowPath,
            "Show &network name / SUBST path / VHD name"
        ),
        5,
        Column::Path,
    ),
    (
        msg!(ChangeDriveShowPlugins, "Show &plugins"),
        5,
        Column::Plugins,
    ),
    (
        msg!(ChangeDriveSortPluginsByHotkey, "Sort plugins by &hotkey"),
        9,
        Column::SortPlugins,
    ),
    (
        msg!(
            ChangeDriveShowRemovableDrive,
            "Show &removable drive parameters"
        ),
        5,
        Column::Removable,
    ),
    (
        msg!(ChangeDriveShowCD, "Show &CD drive parameters"),
        5,
        Column::Cd,
    ),
    (
        msg!(
            ChangeDriveShowNetworkDrive,
            "Show n&etwork drive parameters"
        ),
        5,
        Column::Network,
    ),
    (
        msg!(ChangeDriveShowVirtualDisk, "Detect virtual disks"),
        5,
        Column::Virtual,
    ),
];
/// The boxes of the label and the size in the F9 dialog.
pub(super) const LABEL: usize = 1;
pub(super) const SIZE: usize = 4;
/// The OK button's item in the F9 dialog.
pub(super) const OK_BUTTON: usize = OPTIONS.len() + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    Kind,
    Label,
    ShellName,
    FileSystem,
    Size,
    SizeFloat,
    Path,
    Plugins,
    SortPlugins,
    Removable,
    Cd,
    Network,
    Virtual,
}

fn column(columns: &mut DriveColumns, which: Column) -> &mut bool {
    match which {
        Column::Kind => &mut columns.kind,
        Column::Label => &mut columns.label,
        Column::ShellName => &mut columns.shell_name,
        Column::FileSystem => &mut columns.file_system,
        Column::Size => &mut columns.size,
        Column::SizeFloat => &mut columns.size_float,
        Column::Path => &mut columns.associated_path,
        Column::Plugins => &mut columns.plugins,
        Column::SortPlugins => &mut columns.sort_plugins_by_hotkey,
        Column::Removable => &mut columns.removable,
        Column::Cd => &mut columns.cd,
        Column::Network => &mut columns.network,
        Column::Virtual => &mut columns.virtual_disks,
    }
}

impl App {
    /// F9: FAR's "Change Drive Menu Options" dialog (`ConfigureChangeDriveMode`).
    pub(in crate::app) fn ask_drive_columns(&mut self, side: Side, selected: usize) {
        let mut columns = self.config.drive_columns;
        let mut items: Vec<Item> = OPTIONS
            .iter()
            .zip(2u16..)
            .map(|(&(label, x, which), y)| {
                let checked = match which {
                    Column::Size => columns.shows_size(),
                    _ => *column(&mut columns, which),
                };
                let check = Control::Check {
                    label: label.to_string(),
                    checked,
                };
                let item = Item::new(x, y, check);
                // FAR's `LinkFlags`: the shell's name with the label, the fraction with the size.
                match which {
                    Column::ShellName => item.follows(LABEL),
                    Column::SizeFloat => item.follows(SIZE),
                    _ => item,
                }
            })
            .collect();
        let buttons_y = 3 + u16::try_from(OPTIONS.len()).unwrap_or(0);
        let button = |label: &str, default| Control::Button {
            label: label.to_string(),
            default,
        };
        items.push(Item::new(0, buttons_y - 1, Control::Separator));
        items.push(Item::new(0, buttons_y, button(msg!(Ok, "OK").text(), true)));
        items.push(Item::new(
            0,
            buttons_y,
            button(msg!(Cancel, "Cancel").text(), false),
        ));
        // FAR's `DialogBuilder` sizes it to its labels: 55 for the English, wider for a longer language.
        let width = crate::app::form::labels_width(&items, 55);
        let form = Form::new(
            msg!(ChangeDriveConfigure, "Change Drive Menu Options").text(),
            width,
            buttons_y + 3,
            items,
        );
        self.show_dialog(Dialog::Form {
            form,
            action: FormAction::DriveColumns { side, selected },
        });
    }

    /// The F9 dialog closed: OK keeps its choices; the menu comes back either way.
    pub(in crate::app) fn finish_drive_columns(
        &mut self,
        form: &Form,
        button: Option<usize>,
        side: Side,
        selected: usize,
    ) {
        if button == Some(OK_BUTTON) {
            let mut columns = self.config.drive_columns;
            for (index, &(_, _, which)) in OPTIONS.iter().enumerate() {
                *column(&mut columns, which) = form.is_checked(index);
            }
            // "Show size" with "decimal fraction" is the float style, without it megabytes.
            let any_size = columns.size;
            columns.size = any_size && !columns.size_float;
            columns.size_float &= any_size;
            self.config.drive_columns = columns;
        }
        self.reopen_drive_menu(side, selected);
    }
}
