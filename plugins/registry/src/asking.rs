//! The plugin's windows: a value edited by its type, a new one, its type chosen, where F5 copies to.

use std::io;
use std::path::Path;

use nc_plugin_sdk::system::run_elevated;
use nc_plugin_sdk::{
    ButtonSet, Controls, Dialog, DialogEvent, DialogItem, Host, Menu, MenuItem, Message, msg,
};

use crate::data::{self, KINDS, Shape};
use crate::files::Out;
use crate::regfile::Content;
use crate::work::User;

/// The items of the value's dialog.
const NAME: usize = 1;
const KIND: usize = 3;
const VALUE: usize = 5;
const HINT: usize = 6;
const VALUE_OK: usize = 8;

/// The items of the copy's dialog.
const PATH: usize = 1;
const AS_REG: usize = 2;
const COPY_OK: usize = 4;

/// The edit lines' columns: a path or a key's value is long.
const WIDE: u32 = 60;

/// The lines of a drop-down list show the types a value may be made of; the rest are drivers'.
const COMMON_KINDS: usize = 8;

pub fn title() -> &'static str {
    msg!(Title, "Registry").text()
}

/// The user at the program's screen.
pub struct Screen(pub Host);

impl User for Screen {
    fn ask(&self, lines: &[String], buttons: &[&str]) -> Option<usize> {
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let message = Message::new(title(), &lines).buttons(buttons).warning();
        self.0.show(&message)
    }

    fn stopped(&self, done: u64, item: &str) -> bool {
        self.0.progress(done, 0, item);
        self.0.cancelled()
    }

    fn as_admin(&self, arguments: &str) -> io::Result<u32> {
        run_elevated("reg.exe", arguments)
    }
}

impl Screen {
    pub fn tell(&self, text: &str) {
        // A message without buttons is the program's busy window, gone at once.
        let message = Message::new(title(), &[text])
            .warning()
            .button_set(ButtonSet::Ok);
        self.0.show(&message);
    }

    /// The value `name` edited on a line; none for Esc.
    pub fn edit_value(
        &self,
        name: &str,
        (kind, shape): (u32, Shape),
        line: &str,
    ) -> Option<Content> {
        let dialog = value_dialog(Some(name), (kind, shape), line);
        let (_, content) = self.value(&dialog, Some((kind, shape)))?;
        Some(content)
    }

    /// A new value: its name, type and value; none for Esc.
    pub fn new_value(&self) -> Option<(String, Content)> {
        let (kind, _) = KINDS[0];
        self.value(&value_dialog(None, (kind, data::shape_of(kind)), ""), None)
    }

    fn value(&self, dialog: &Dialog, edited: Option<(u32, Shape)>) -> Option<(String, Content)> {
        let mut typed = None;
        self.0.dialog_with(dialog, |event, controls| {
            let (kind, shape) = edited.unwrap_or_else(|| chosen_kind(controls));
            match event {
                DialogEvent::Changed(KIND) => {
                    controls.set_text(HINT, hint(shape));
                }
                DialogEvent::Close(Some(VALUE_OK)) => {
                    match data::from_line(kind, shape, &controls.value(VALUE).text) {
                        Ok(data) => typed = Some((controls.value(NAME).text, (kind, data))),
                        Err(text) => {
                            self.tell(&text);
                            return false;
                        }
                    }
                }
                _ => {}
            }
            true
        });
        typed
    }

    /// The type chosen in the place of `kind`; none for Esc.
    pub fn choose_kind(&self, kind: u32) -> Option<u32> {
        let items = KINDS
            .iter()
            .map(|(known, name)| MenuItem::new(name).checked(*known == kind))
            .collect();
        let at = KINDS.iter().position(|(known, _)| *known == kind);
        let menu = Menu::new(msg!(TypeTitle, "Value's type").text(), items)
            .selected(at.unwrap_or(0))
            .help("Values");
        let chosen = self.0.menu(&menu)?.item?;
        KINDS.get(chosen).map(|(kind, _)| *kind)
    }

    /// Where F5 (`moving`: F6) writes the entries: `keys`, a key is among them - then one `.reg` file.
    pub fn copy_out(&self, folder: &Path, reg_name: &str, keys: bool, moving: bool) -> Option<Out> {
        let paths = Paths::new(folder, reg_name);
        let mut out = None;
        self.0
            .dialog_with(&copy_dialog(&paths, keys, moving), |event, controls| {
                let reg = controls.value(AS_REG).checked();
                let typed = controls.value(PATH).text;
                match event {
                    DialogEvent::Changed(AS_REG) => {
                        // The path offered goes with the choice, one typed stays.
                        if typed == *paths.offered(!reg) {
                            controls.set_text(PATH, paths.offered(reg));
                        }
                    }
                    DialogEvent::Close(Some(COPY_OK)) if typed.trim().is_empty() => return false,
                    DialogEvent::Close(Some(COPY_OK)) => {
                        out = Some(Out::of(&typed, folder, reg, reg_name));
                    }
                    _ => {}
                }
                true
            });
        out
    }
}

/// The paths the copy's dialog offers: the other panel's folder, or a `.reg` file in it.
struct Paths {
    folder: String,
    file: String,
}

impl Paths {
    fn new(folder: &Path, reg_name: &str) -> Self {
        Self {
            folder: folder.display().to_string(),
            file: folder.join(reg_name).display().to_string(),
        }
    }

    fn offered(&self, reg: bool) -> &String {
        if reg { &self.file } else { &self.folder }
    }
}

fn chosen_kind(controls: &Controls) -> (u32, Shape) {
    let chosen = usize::try_from(controls.value(KIND).state).unwrap_or(0);
    let (kind, _) = KINDS.get(chosen).unwrap_or(&KINDS[0]);
    (*kind, data::shape_of(*kind))
}

/// How a value of the shape is written on the line.
fn hint(shape: Shape) -> &'static str {
    match shape {
        Shape::Text => msg!(HintText, "Text as it is").text(),
        Shape::Lines => msg!(HintLines, "The first string; F4 then edits them all").text(),
        Shape::Number => msg!(HintNumber, "Decimal, or hexadecimal after 0x").text(),
        Shape::Bytes => msg!(HintBytes, "Hexadecimal digits in pairs: 01 AB FF").text(),
    }
}

/// The value's dialog: `name` one that is there (its name and type stay), none for a new one.
fn value_dialog(name: Option<&str>, (kind, shape): (u32, Shape), line: &str) -> Dialog {
    let there = name.is_some();
    let title = match there {
        true => msg!(EditTitle, "Edit value").text(),
        false => msg!(NewTitle, "New value").text(),
    };
    let type_name = data::type_name(kind);
    let kinds: Vec<&str> = match there {
        true => vec![type_name.as_str()],
        false => (KINDS.iter().take(COMMON_KINDS))
            .map(|(_, name)| *name)
            .collect(),
    };
    let name_line = DialogItem::edit(name.unwrap_or_default())
        .width(WIDE)
        .disabled(there);
    let value_line = DialogItem::edit(line).width(WIDE);
    let (name_line, value_line) = match there {
        true => (name_line, value_line.focus()),
        false => (name_line.focus(), value_line),
    };
    let items = vec![
        DialogItem::text(msg!(LabelName, "&Name (empty: the key's default value):").text()),
        name_line,
        DialogItem::text(msg!(LabelType, "&Type:").text()),
        DialogItem::list(&kinds, 0).disabled(there),
        DialogItem::text(msg!(LabelValue, "&Value:").text()),
        value_line,
        DialogItem::text(hint(shape)),
        DialogItem::separator(),
        DialogItem::button(msg!(Ok, "OK").text()).default_button(),
        DialogItem::button(msg!(Cancel, "Cancel").text()).same_row(),
    ];
    Dialog::new(title, items).help("Values")
}

fn copy_dialog(paths: &Paths, keys: bool, moving: bool) -> Dialog {
    let (title, button) = match moving {
        true => (msg!(MoveTitle, "Move"), msg!(Move, "&Move")),
        false => (msg!(CopyTitle, "Copy"), msg!(Copy, "&Copy")),
    };
    let items = vec![
        DialogItem::text(msg!(CopyTo, "To the disk:").text()),
        DialogItem::edit(paths.offered(keys))
            .width(WIDE)
            .edit_path()
            .focus(),
        DialogItem::check(msg!(AsReg, "As one .&reg file").text(), keys).disabled(keys),
        DialogItem::separator(),
        DialogItem::button(button.text()).default_button(),
        DialogItem::button(msg!(Cancel, "Cancel").text()).same_row(),
    ];
    Dialog::new(title.text(), items).help("Copy")
}

#[cfg(test)]
#[path = "asking_tests.rs"]
mod tests;
