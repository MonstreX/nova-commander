//! FAR's file associations (`filetype.cpp`, `ProcessLocalFileTypes`): Enter, Ctrl+PgDn, F3, Alt+F3, F4 and
//! Alt+F4 on a file first look for the associations whose masks take its name and that have a command
//! for that key. None: the key does what it does without them. One: its command runs, its special symbols
//! speaking of the file; more: FAR's "Select association" menu, each line the association's description
//! (or its command). The command runs as the user menu's lines do; Enter's goes into the command history.

use super::dialog::{Dialog, ListAction};
use super::metasymbols::expand_label;
use super::user_menu::without_marks;
use super::{App, Command};
use crate::lang::msg;
use crate::platform::files::AsText as _;
use crate::settings::{Association, AssociationCommand};
use crate::vfs::FileMask;

/// The key a file was opened with (FAR's `FILETYPE_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssocMode {
    Execute,
    AltExecute,
    View,
    AltView,
    Edit,
    AltEdit,
}

impl AssocMode {
    pub const ALL: [Self; 6] = [
        Self::Execute,
        Self::AltExecute,
        Self::View,
        Self::AltView,
        Self::Edit,
        Self::AltEdit,
    ];

    /// FAR's labels in the association's dialog.
    pub fn label(self) -> &'static str {
        match self {
            Self::Execute => msg!(FileAssocExec, "E&xecute command (used for Enter):").text(),
            Self::AltExecute => {
                msg!(FileAssocAltExec, "Exec&ute command (used for Ctrl+PgDn):").text()
            }
            Self::View => msg!(FileAssocView, "&View command (used for F3):").text(),
            Self::AltView => msg!(FileAssocAltView, "V&iew command (used for Alt+F3):").text(),
            Self::Edit => msg!(FileAssocEdit, "&Edit command (used for F4):").text(),
            Self::AltEdit => msg!(FileAssocAltEdit, "Edit comm&and (used for Alt+F4):").text(),
        }
    }
}

/// The file an association's command speaks of: the name its masks are matched against, the file its
/// symbols name, and the folder it runs in when that is not the panel's (FAR's `ProcessLocalFileTypes`'
/// `Name` and `CurrentDirectory`: Find file's results run it in the found file's folder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssocTarget {
    pub name: String,
    pub current: String,
    pub dir: Option<std::path::PathBuf>,
}

/// The command of `association` for `mode`.
pub fn command_of(association: &Association, mode: AssocMode) -> &AssociationCommand {
    match mode {
        AssocMode::Execute => &association.execute,
        AssocMode::AltExecute => &association.alt_execute,
        AssocMode::View => &association.view,
        AssocMode::AltView => &association.alt_view,
        AssocMode::Edit => &association.edit,
        AssocMode::AltEdit => &association.alt_edit,
    }
}

pub fn command_of_mut(association: &mut Association, mode: AssocMode) -> &mut AssociationCommand {
    match mode {
        AssocMode::Execute => &mut association.execute,
        AssocMode::AltExecute => &mut association.alt_execute,
        AssocMode::View => &mut association.view,
        AssocMode::AltView => &mut association.alt_view,
        AssocMode::Edit => &mut association.edit,
        AssocMode::AltEdit => &mut association.alt_edit,
    }
}

/// The associations for `name` and `mode`, in their order: the line each shows and its command;
/// `mask` reads their masks.
pub fn matching(
    associations: &[Association],
    name: &str,
    mode: AssocMode,
    mask: &dyn Fn(&str) -> Option<FileMask>,
) -> Vec<(String, String)> {
    (associations.iter())
        .filter(|association| mask(&association.masks).is_some_and(|mask| mask.matches(name)))
        .filter_map(|association| {
            let command = command_of(association, mode);
            (command.on && !command.command.trim().is_empty())
                .then(|| (association.description.clone(), command.command.clone()))
        })
        .collect()
}

impl App {
    /// F3 and F4 with their Alt and Ctrl+Shift forms (FAR's `FileList::ProcessKey`): Ctrl+Shift's the
    /// program's viewer and editor past the associations and the external ones (review R1v D1).
    pub(super) fn open_by_key(&mut self, command: Command) {
        match command {
            Command::View => self.open_viewer_by(AssocMode::View),
            Command::ViewAlt => self.open_viewer_by(AssocMode::AltView),
            Command::Edit => self.open_editor_by(AssocMode::Edit),
            Command::EditAlt => self.open_editor_by(AssocMode::AltEdit),
            Command::ViewInternal => self.open_viewer(),
            Command::EditInternal if !self.folder_attributes() => self.open_editor(),
            _ => {}
        }
    }

    /// FAR's F3 / Alt+F3 (`FileList::ProcessKey`): the file's association, else the external viewer
    /// when the key is its (F3 with "Use external viewer", Alt+F3 without) and it has a command, else
    /// the program's viewer.
    fn open_viewer_by(&mut self, mode: AssocMode) {
        if self.open_by_association(mode) {
            return;
        }
        let settings = &self.config.viewer_settings;
        let external = (mode == AssocMode::AltView) != settings.use_external;
        let command = settings.external_command.clone();
        if external && self.run_external(&command, AssocMode::View) {
            return;
        }
        // A plugin that shows the file its own way where the program's viewer would (API 17,
        // PictureView's viewer hook; review I5: it went before the external viewer); Ctrl+Shift+F3 never.
        if !self.view_by_plugins() {
            self.open_viewer();
        }
    }

    /// FAR's `ProcessExternal`: the external viewer's or editor's command for the current file, its
    /// metasymbols the file's; false without a command or a file.
    fn run_external(&mut self, command: &str, mode: AssocMode) -> bool {
        let command = command.trim();
        let Some(path) = self.current_file().filter(|_| !command.is_empty()) else {
            return false;
        };
        let name = path.file_name().map(|name| name.text().into_owned());
        let target = AssocTarget {
            name: name.unwrap_or_default(),
            current: self.menu_facts().active.current,
            dir: None,
        };
        self.run_association(command, mode, target);
        true
    }

    /// FAR's F4 / Alt+F4: the file's association, else the external editor when the key is its (F4
    /// with "Use external editor", Alt+F4 without) and it has a command, else the program's editor.
    /// On a folder: its attributes, as Ctrl+A (FAR's `FileList::ProcessKey`, R7 review D8).
    fn open_editor_by(&mut self, mode: AssocMode) {
        if self.folder_attributes() {
            return;
        }
        if self.open_by_association(mode) {
            return;
        }
        let settings = &self.config.editor_settings;
        let external = (mode == AssocMode::AltEdit) != settings.use_external;
        let command = settings.external_command.clone();
        if !(external && self.run_external(&command, AssocMode::Edit)) {
            self.open_editor();
        }
    }

    /// On a folder: its attributes, as Ctrl+A (true).
    fn folder_attributes(&mut self) -> bool {
        let folder = (self.active_panel().current()).is_some_and(|entry| entry.is_dir);
        if folder {
            self.execute(Command::Attributes);
        }
        folder
    }

    /// The file under the cursor (on the quick view, the file it shows) opened with `mode` by its
    /// associations; false when it has none.
    pub(super) fn open_by_association(&mut self, mode: AssocMode) -> bool {
        let Some(name) = self.quick_view_file().or_else(|| {
            let entry = self
                .active_panel()
                .current()
                .filter(|entry| !entry.is_dir)?;
            // A plugin's entry of a real file is matched by that file's name, as FAR's (P2.4).
            let real = (entry.real_path.as_deref())
                .and_then(std::path::Path::file_name)
                .map(|name| name.text().into_owned());
            Some(real.unwrap_or_else(|| entry.name.clone()))
        }) else {
            return false;
        };
        let target = AssocTarget {
            name,
            current: self.menu_facts().active.current,
            dir: None,
        };
        self.open_target_by_association(target, mode)
    }

    /// `target` opened with `mode` by its associations; false when it has none.
    pub(super) fn open_target_by_association(
        &mut self,
        target: AssocTarget,
        mode: AssocMode,
    ) -> bool {
        let found = matching(&self.config.associations, &target.name, mode, &|text| {
            self.file_mask(text)
        });
        if found.is_empty() {
            return false;
        }
        let mut facts = self.menu_facts();
        facts.active.current.clone_from(&target.current);
        let commands: Vec<String> = found.iter().map(|(_, command)| command.clone()).collect();
        if let [command] = commands.as_slice() {
            self.run_association(command, mode, target);
            return true;
        }
        let items = (found.iter())
            .map(|(description, command)| {
                let shown = if description.is_empty() {
                    command
                } else {
                    description
                };
                without_marks(&expand_label(shown, &facts))
            })
            .collect();
        self.show_dialog(Dialog::List {
            title: msg!(SelectAssocTitle, "Select association").to_string(),
            items,
            cursor: 0,
            top: Default::default(),
            action: ListAction::Association(commands, mode, Box::new(target)),
        });
        true
    }

    /// The association's command for `target`; Enter's goes into the history as it runs, its symbols
    /// replaced and its questions answered. Its questions have no title, as FAR's.
    pub(super) fn run_association(&mut self, command: &str, mode: AssocMode, target: AssocTarget) {
        let line = super::user_menu_run::RunLine {
            text: command.to_string(),
            current: target.current,
            dir: target.dir,
            unselect: false,
            note: mode == AssocMode::Execute,
            title: String::new(),
            group: 0,
        };
        self.queue_run("", vec![line]);
    }
}

#[cfg(test)]
#[path = "associations_tests.rs"]
mod tests;
