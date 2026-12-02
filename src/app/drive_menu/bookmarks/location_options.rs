//! F9 in far2l's location menu: "Location Menu Options" (`panel.cpp`'s `ConfigureChangeDriveMode`): the
//! mounts shown, their exceptions and second and third columns (disabled with the mounts off, far2l's
//! `LinkFlags`), the bookmarks and the plugins shown; OK keeps them, the menu comes back either way.

use crate::app::App;
use crate::app::dialog::{Dialog, FormAction};
use crate::app::drive_actions::MenuPlace;
use crate::app::form::{Control, Form, Item};
use crate::app::line_input::LineInput;
use crate::lang::{Msg, msg};

const TITLE: Msg = msg!(DriveLocationMenuOptions, "Location Menu Options");
const MOUNTS: usize = 0;
const EXCEPTIONS: usize = 2;
const COLUMN2: usize = 4;
const COLUMN3: usize = 6;
const BOOKMARKS: usize = 7;
const PLUGINS: usize = 8;
const OK: usize = 10;
/// far2l's `AddEditField(.., 28)` after its label.
const EDIT_WIDTH: u16 = 28;
const EDIT_X: u16 = 20;

fn check(label: &str, checked: bool, y: u16) -> Item {
    Item::new(
        5,
        y,
        Control::Check {
            label: label.to_string(),
            checked,
        },
    )
}

/// far2l's dialog with the values the program has.
pub(super) fn form(app: &App) -> Form {
    let options = &app.config.location_menu;
    let edit = |text: &str, y: u16| {
        let mut item =
            Item::new(EDIT_X, y, Control::Edit(LineInput::with_text(text))).follows(MOUNTS);
        item.width = EDIT_WIDTH;
        item.disabled = !options.show_mounts;
        item
    };
    let label = |text: &str, y: u16| Item::new(5, y, Control::Label(text.to_string()));
    let button = |text: &str, default| {
        Item::new(
            0,
            9,
            Control::Button {
                label: text.to_string(),
                default,
            },
        )
    };
    let items = vec![
        check(
            msg!(DriveShowMountpoints, "Show &mountpoints").text(),
            options.show_mounts,
            2,
        ),
        label(msg!(DriveExceptions, "Exceptions:").text(), 3),
        edit(&options.exceptions, 3),
        label(msg!(DriveSecondColumn, "Second column:").text(), 4),
        edit(&options.column2, 4),
        label(msg!(DriveThirdColumn, "Third column:").text(), 5),
        edit(&options.column3, 5),
        check(
            msg!(DriveShowBookmarks, "Show &bookmarks").text(),
            options.show_bookmarks,
            6,
        ),
        check(
            msg!(ChangeDriveShowPlugins, "Show &plugins").text(),
            app.config.drive_columns.plugins,
            7,
        ),
        Item::new(0, 8, Control::Separator),
        button(msg!(Ok, "OK").text(), true),
        button(msg!(Cancel, "Cancel").text(), false),
    ];
    Form::new(TITLE.text(), EDIT_X + EDIT_WIDTH + 6, 12, items)
}

impl App {
    /// F9 on far2l's location menu.
    pub(in crate::app) fn ask_location_options(&mut self, place: MenuPlace) {
        let form = form(self);
        self.show_dialog(Dialog::Form {
            form,
            action: FormAction::LocationOptions(place),
        });
    }

    /// OK keeps the choices; the menu comes back read with them either way.
    pub(in crate::app) fn finish_location_options(
        &mut self,
        form: &Form,
        button: Option<usize>,
        place: MenuPlace,
    ) {
        if button == Some(OK) {
            let options = &mut self.config.location_menu;
            options.show_mounts = form.is_checked(MOUNTS);
            options.exceptions = form.edit_text(EXCEPTIONS).to_string();
            options.column2 = form.edit_text(COLUMN2).to_string();
            options.column3 = form.edit_text(COLUMN3).to_string();
            options.show_bookmarks = form.is_checked(BOOKMARKS);
            self.config.drive_columns.plugins = form.is_checked(PLUGINS);
        }
        self.reopen_drive_menu(place.side, place.selected);
    }
}

#[cfg(test)]
#[path = "location_options_tests.rs"]
mod tests;
