//! FAR's copy, move and link dialogs (F5 / F6 / Alt+F6, `far/copy.cpp` `ShellCopy::ShellCopy`): the
//! same items at the same places. Turning the answers into an operation is `fileops`' job.

use super::App;
use super::dialog::{Dialog, FormAction};
use super::form::Form;
use crate::jobs::transfer::{Keep, Rights};
use crate::lang::{Msg, msg};
use crate::platform::files::AsText as _;
use crate::platform::files::NewLink;
use crate::vfs::VfsPath;

mod forms;
mod links;
mod remote;
mod targets;

use forms::{link_form, transfer_form};
use links::link_choice;
pub use links::link_types;
pub use remote::{RemoteSide, settle_dialog};
pub use targets::split_targets;
pub(super) use targets::unquote;

/// FAR's `DlgW` and `DlgH`.
const WIDTH: u16 = 76;
const HEIGHT: u16 = 17;

/// The items by index (FAR's `ID_SC_*`).
pub const TARGET: usize = 1;
pub const SECURITY_DEFAULT: usize = 4;
pub const SECURITY_COPY: usize = 5;
pub const SECURITY_INHERIT: usize = 6;
pub const EXISTING: usize = 9;
pub const PRESERVE_TIMESTAMPS: usize = 10;
pub const LINK_CONTENTS: usize = 11;
pub const MULTIPLE_TARGETS: usize = 12;
/// Not FAR's: the owner's, beside several destinations, so FAR's rows stay where they are.
pub const VERIFY: usize = 13;
pub const USE_FILTER: usize = 15;
pub const COPY_BUTTON: usize = 17;
pub const TREE: usize = 18;
pub const FILTER: usize = 19;

/// FAR's link dialog: the copy dialog without access rights, timestamps and link contents, its rows
/// moved up (`DlgH` 14).
const LINK_HEIGHT: u16 = 14;
pub const LINK_TYPE: usize = 4;
pub const LINK_MULTIPLE_TARGETS: usize = 5;
pub const LINK_USE_FILTER: usize = 7;
pub const LINK_BUTTON: usize = 9;
pub const LINK_TREE: usize = 10;
pub const LINK_FILTER: usize = 11;
/// What F5, F6 and Alt+F6 do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Copy,
    Move,
    Link,
}

impl Operation {
    /// The button that starts it.
    pub fn button(self) -> usize {
        match self {
            Self::Link => LINK_BUTTON,
            Self::Copy | Self::Move => COPY_BUTTON,
        }
    }

    /// Its "F10-Tree" (`tree_panel::target_tree`).
    pub fn tree_button(self) -> usize {
        match self {
            Self::Link => LINK_TREE,
            Self::Copy | Self::Move => TREE,
        }
    }
}

/// The lines of "Already existing files" (FAR's `CM_*`).
pub const EXISTING_LINES: [Msg; 6] = [
    msg!(CopyAsk, "&Ask"),
    msg!(CopyOverwrite, "&Overwrite"),
    msg!(CopySkip, "&Skip"),
    msg!(CopyRename, "R&ename"),
    msg!(CopyAppend, "A&ppend"),
    msg!(CopyOnlyNewerFiles, "Only ne&wer file(s)"),
];
/// The marked line after the separator: "Also ask on R/O files".
pub const ASK_READ_ONLY_LINE: usize = EXISTING_LINES.len() + 1;

/// What the dialog was answered with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferAnswers {
    pub targets: Vec<String>,
    pub existing: usize,
    pub ask_read_only: bool,
    /// 0 Default, 1 Copy, 2 Inherit.
    pub security: usize,
    pub preserve_timestamps: bool,
    pub link_contents: bool,
    /// far2l's "Smartly copy link or target file".
    pub smart_links: bool,
    pub verify: bool,
    /// Alt+F6's "Link type".
    pub link: Option<NewLink>,
    /// FAR's "Use filter": Copy's filter takes what goes.
    pub use_filter: bool,
    /// A server's side's transfer settings (ADR-0037), not the form's: its plugin's dialog's.
    pub transfer_settings: Option<crate::vfs::transfer_settings::TransferSettings>,
}

impl TransferAnswers {
    /// What the operation keeps besides the contents.
    pub fn keep(&self) -> Keep {
        Keep {
            timestamps: self.preserve_timestamps,
            rights: match self.security {
                1 => Rights::Copy,
                2 => Rights::Inherit,
                _ => Rights::Default,
            },
            link_contents: self.link_contents,
            smart_links: self.smart_links,
            verify: self.verify,
        }
    }

    pub fn from_form(form: &Form, operation: Operation) -> Self {
        if operation == Operation::Link {
            return Self::from_link_form(form);
        }
        let move_ = operation == Operation::Move;
        let target = form.edit_text(TARGET);
        let targets = if !move_ && form.is_checked(MULTIPLE_TARGETS) {
            split_targets(target)
        } else {
            vec![unquote(target)]
        };
        let security = [SECURITY_DEFAULT, SECURITY_COPY, SECURITY_INHERIT]
            .iter()
            .position(|&index| form.is_checked(index))
            .unwrap_or(0);
        Self {
            targets,
            existing: form.chosen(EXISTING),
            ask_read_only: form.line_checked(EXISTING, ASK_READ_ONLY_LINE),
            security,
            preserve_timestamps: form.is_checked(PRESERVE_TIMESTAMPS),
            link_contents: link_choice(form) == (true, false),
            smart_links: link_choice(form) == (false, true),
            verify: form.is_checked(VERIFY),
            link: None,
            use_filter: form.is_checked(USE_FILTER),
            transfer_settings: None,
        }
    }

    fn from_link_form(form: &Form) -> Self {
        let target = form.edit_text(TARGET);
        let targets = if form.is_checked(LINK_MULTIPLE_TARGETS) {
            split_targets(target)
        } else {
            vec![unquote(target)]
        };
        let kind = link_types()
            .get(form.chosen(LINK_TYPE))
            .map(|(_, kind)| *kind);
        Self {
            targets,
            existing: 0,
            ask_read_only: true,
            security: 0,
            preserve_timestamps: false,
            link_contents: false,
            smart_links: false,
            verify: false,
            link: kind.or(Some(NewLink::Hard)),
            use_filter: form.is_checked(LINK_USE_FILTER),
            transfer_settings: None,
        }
    }
}

impl App {
    /// The copy, move or link dialog's button: the filters, the tree, or the operation - into a plugin's
    /// panel when its target was left as the plugin's format (FAR's `ShellCopy` `ToPlugin`).
    pub(super) fn finish_transfer_form(
        &mut self,
        action: FormAction,
        form: &Form,
        button: Option<usize>,
    ) {
        let FormAction::Transfer {
            operation, remote, ..
        } = &action
        else {
            return;
        };
        let operation = *operation;
        if super::transfer_filter::is_filter_button(operation, button) {
            return self.open_copy_filters(form, action);
        }
        if button == Some(operation.tree_button()) {
            let dialog = Dialog::Form {
                form: form.clone(),
                action,
            };
            return self.open_target_tree(dialog, super::tree_panel::TreeMode::Active);
        }
        if remote.is_some() && button == Some(remote::SETTINGS_BUTTON) {
            let dialog = Dialog::Form {
                form: form.clone(),
                action,
            };
            return self.settle_transfer(dialog, true, true);
        }
        if button != Some(operation.button()) {
            return;
        }
        let mut answers = TransferAnswers::from_form(form, operation);
        if answers.targets.is_empty() {
            // FAR's `MCopyIncorrectTargetList`: destinations with no name; the dialog stays.
            let back = Dialog::Form {
                form: form.clone(),
                action,
            };
            return self.show_dialog(Dialog::Confirm {
                title: msg!(Warning, "Warning").to_string(),
                lines: vec![msg!(CopyIncorrectTargetList, "Incorrect target list").to_string()],
                buttons: vec![msg!(Ok, "OK").text()],
                focused: 0,
                danger: true,
                action: super::dialog::ConfirmAction::BackToDialog(Box::new(back)),
            });
        }
        let FormAction::Transfer {
            sources,
            to_plugin,
            remote,
            ..
        } = action
        else {
            return;
        };
        let plugin_text = to_plugin.as_ref().map(|target| target.text.as_str());
        self.expand_targets(&mut answers.targets, plugin_text);
        answers.transfer_settings = remote.map(|side| side.settings);
        if let Some(line) = links::link_line(form).filter(|_| operation != Operation::Link) {
            self.prefs.how_copy_symlink = line;
        }
        // FAR keeps the box as the copy / move left it (copy.cpp: `CMOpt.PreserveTimestamps`).
        if operation != Operation::Link {
            self.prefs.copy_preserve_timestamps = answers.preserve_timestamps;
        }
        let moving = operation == Operation::Move;
        match to_plugin.filter(|target| answers.targets == [target.text.clone()]) {
            Some(target) if target.takes_paths && !target.program_copies => {
                return self.put_into(&target.dir, &sources, moving);
            }
            Some(target) => answers.targets = vec![target.dir.to_string()],
            None => {}
        }
        self.start_transfer(&sources, &answers, operation);
    }

    pub(super) fn ask_copy(&mut self) {
        self.ask_transfer(Operation::Copy);
    }

    pub(super) fn ask_move(&mut self) {
        self.ask_transfer(Operation::Move);
    }

    pub(super) fn ask_link(&mut self) {
        self.ask_transfer(Operation::Link);
    }

    /// A drop with the mouse (FAR's `KEY_DRAGCOPY`, `KEY_DRAGMOVE`): the dialog of F5 or F6 from the
    /// active panel, for the folder under the other panel's cursor when there is one (`ToSubdir`).
    pub(super) fn ask_drop(&mut self, moving: bool) {
        let passive = self.passive_panel();
        let target_dir = match passive
            .current()
            .filter(|entry| entry.is_dir && !entry.is_parent)
        {
            Some(entry) => passive.path.join(&entry.name).to_string(),
            None => passive.path.to_string(),
        };
        let operation = if moving {
            Operation::Move
        } else {
            Operation::Copy
        };
        // FAR's `Ask = !Drag || Confirm.Drag`: without the confirmation the operation starts with what
        // its dialog would offer.
        self.ask_transfer_to(operation, target_dir, self.prefs.confirm.drag);
    }

    fn ask_transfer(&mut self, operation: Operation) {
        let target_dir = self.transfer_target_dir();
        self.ask_transfer_to(operation, target_dir, true);
    }

    /// The folder F5 / F6 offer: the passive panel's; FAR's info panel and quick view stand in the folder
    /// of the panel beside them (their `m_CurDir`), so with one of them passive that folder.
    pub(super) fn transfer_target_dir(&self) -> String {
        let passive = self.active.other();
        let beside = self.info_side() == Some(passive) || self.quick_view_side() == Some(passive);
        match beside {
            true => self.active_panel().path.to_string(),
            false => self.passive_panel().path.to_string(),
        }
    }

    /// The items of the active panel, or the tree's folder (`tree_panel::operations`).
    /// `ask`: the dialog comes up; else the operation starts as its button would start it.
    fn ask_transfer_to(&mut self, operation: Operation, target_dir: String, ask: bool) {
        let move_ = operation == Operation::Move;
        // FAR's `ToPlugin`: into a shown plugin's panel the target is its format (not for a link).
        let to_plugin = self.plugin_target();
        if let Some(folder) = self.tree_folder_below_root() {
            // FAR's tree: Alt+F6 into a plugin's panel does nothing (`treelist.cpp`).
            if operation == Operation::Link && to_plugin.is_some() {
                return;
            }
            // FAR's tree: its folder's whole path (`GetSelName`) when the other panel is in it.
            let Some(folder) = folder else {
                return;
            };
            let path = folder.text().into_owned();
            let target = if crate::platform::files::same_path(&path, &target_dir) {
                quote_target(path, move_)
            } else {
                initial_target(&[], &path, &target_dir, move_)
            };
            let sources = vec![VfsPath::local(&folder)];
            let dialog = self.transfer_dialog(operation, sources, &target, false, to_plugin);
            return self.offer_transfer(dialog, ask);
        }
        // FAR: no links on a plugin panel; a plugin that writes its files out shows its own dialog.
        if operation == Operation::Link && self.active_panel().path.as_local().is_none()
            || self.get_from_plugin(operation, to_plugin.is_some())
        {
            return;
        }
        let panel = self.active_panel();
        let has_files = panel.targets_have_files();
        let (sources, source_dir) = (panel.targets(), panel.path.to_string());
        if sources.is_empty() {
            return;
        }
        let target = initial_target(&sources, &source_dir, &target_dir, move_);
        let to_plugin = to_plugin.filter(|_| operation != Operation::Link);
        let dialog = self.transfer_dialog(operation, sources, &target, has_files, to_plugin);
        self.offer_transfer(dialog, ask);
    }

    /// The dialog up, or (`ask` false) its button pressed at once; with a server's side once its
    /// plugin's transfer settings are there (ADR-0037).
    pub(super) fn offer_transfer(&mut self, dialog: Dialog, ask: bool) {
        if let Dialog::Form {
            action: FormAction::Transfer {
                remote: Some(_), ..
            },
            ..
        } = &dialog
        {
            return self.settle_transfer(dialog, false, ask);
        }
        match dialog {
            Dialog::Form {
                form,
                action: action @ FormAction::Transfer { operation, .. },
            } if !ask => self.finish_transfer_form(action, &form, Some(operation.button())),
            dialog => self.show_dialog(dialog),
        }
    }

    /// The dialog of `operation` for `sources` with `target` in its line; `has_files`: files are among
    /// them.
    pub(super) fn ask_transfer_of(
        &mut self,
        operation: Operation,
        sources: Vec<VfsPath>,
        target: &str,
        has_files: bool,
        to_plugin: Option<PluginTarget>,
    ) {
        let dialog = self.transfer_dialog(operation, sources, target, has_files, to_plugin);
        self.offer_transfer(dialog, true);
    }

    fn transfer_dialog(
        &self,
        operation: Operation,
        sources: Vec<VfsPath>,
        target: &str,
        has_files: bool,
        to_plugin: Option<PluginTarget>,
    ) -> Dialog {
        let move_ = operation == Operation::Move;
        let target = to_plugin
            .as_ref()
            .map_or(target, |plugin| plugin.text.as_str());
        // FAR's tree names its folder by its whole path.
        let prompt = prompt(&sources, operation, self.tree_has_keys());
        let mut form = if operation == Operation::Link {
            // FAR: a hard link when files are among the items, a junction for folders alone.
            link_form(&prompt, target, has_files)
        } else {
            let mut form = transfer_form(&prompt, target, move_);
            links::choose_link_line(&mut form, self.prefs.how_copy_symlink);
            form.set_checked(PRESERVE_TIMESTAMPS, self.prefs.copy_preserve_timestamps);
            // FAR's `CM_ASKRO` checked by Confirmations > "Overwrite and delete R/O files".
            let ask_read_only = self.config.delete_settings.confirm_read_only;
            form.set_line_checked(EXISTING, ASK_READ_ONLY_LINE, ask_read_only);
            form
        };
        // FAR: no filter for a single file.
        let single_file = sources.len() == 1 && has_files;
        super::transfer_filter::prepare(&mut form, operation, single_file);
        // FAR's `no_tree`: the tree's button gone with the tree turned off.
        let no_tree = self.prefs.tree.turn_off_completely;
        let tree = &mut form.items[operation.tree_button()];
        (tree.hidden, tree.disabled) = (no_tree, no_tree);
        let remote = (operation != Operation::Link)
            .then(|| self.remote_side(&sources, to_plugin.as_ref()))
            .flatten();
        if let Some(side) = &remote {
            remote::show_settings(&mut form, &side.settings);
        }
        Dialog::Form {
            form,
            action: FormAction::Transfer {
                sources,
                operation,
                to_plugin,
                remote: remote.map(Box::new),
            },
        }
    }

    /// The server's side of a copy (ADR-0037): the target's panel when the program copies into it,
    /// else the sources' when the program copies out of it (the active panel shows them).
    fn remote_side(
        &self,
        sources: &[VfsPath],
        to_plugin: Option<&PluginTarget>,
    ) -> Option<RemoteSide> {
        let side = |path: &VfsPath, upload| RemoteSide {
            path: path.clone(),
            upload,
            settings: crate::vfs::transfer_settings::TransferSettings::default(),
        };
        if let Some(target) = to_plugin.filter(|target| target.program_copies) {
            return Some(side(&target.dir, true));
        }
        let active = self.active_panel();
        let from_it = sources
            .iter()
            .any(|source| source.parent().as_ref() == Some(&active.path));
        (active.look.program_copies && from_it && self.plugins.host.is_plugin_panel(&active.path))
            .then(|| side(&active.path, false))
    }
}

/// The passive panel a plugin's as the copy dialog's target (FAR's `ToPlugin`, `copy.cpp`): the text
/// offered (`<format>:`, `::` without one), the folder it stands for and whether its plugin takes paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginTarget {
    pub text: String,
    pub dir: VfsPath,
    pub takes_paths: bool,
    /// The program copies into it (ADR-0037): its `takes_paths` is not for F5 / F6.
    pub program_copies: bool,
}

/// FAR's `MCopyFile` / `MCopyFiles`, the move and the link ones: `Copy "a.txt" to:`, `Copy 3 items
/// to:`, `Create link to "a.txt" in:`.
/// `whole`: the item by its whole path, cut at its end with FAR's ellipsis where the line ends (FAR's
/// `truncate_right` in its dialog's box).
fn prompt(sources: &[VfsPath], operation: Operation, whole: bool) -> String {
    let to_word = msg!(CMLTargetTO, "t&o");
    let (one, several, to) = match operation {
        Operation::Copy => (
            msg!(CopyFile, "Copy {0} {1}:"),
            msg!(CopyFiles, "Copy {0} item{1} {2}:"),
            to_word,
        ),
        Operation::Move => (
            msg!(MoveFile, "Rename or move {0} {1}:"),
            msg!(MoveFiles, "Rename or move {0} item{1} {2}:"),
            to_word,
        ),
        Operation::Link => (
            msg!(LinkFile, "Create link to {0} {1}:"),
            msg!(LinkFiles, "Create links to {0} item{1} {2}:"),
            msg!(CMLTargetIN, "&in"),
        ),
    };
    // FAR's `escape_ampersands`: a name's `&` is shown, not a hotkey.
    let quoted = |name: &str| format!("\"{}\"", name.replace('&', "&&"));
    match sources {
        [single] if whole => {
            // The box's inside less the words around the name (`&` draws nothing).
            let words = (one.fill(&[&"\"\"", &to]).chars())
                .filter(|&ch| ch != '&')
                .count();
            let room = usize::from(WIDTH - 4 - 3 - 2).saturating_sub(words);
            let path = single.to_string();
            let name = crate::app::text_cut::truncate_right(&path, room);
            one.fill(&[&quoted(&name), &to])
        }
        [single] => one.fill(&[&quoted(&name_of(single)), &to]),
        _ => several.fill(&[
            &sources.len(),
            &crate::lang::items_ending(sources.len()),
            &to,
        ]),
    }
}

/// FAR: the other panel's folder with a slash; the item's own name when that folder is this one and one
/// item is copied. A copy target with `,` or `;` is quoted, so "several destinations" keeps it whole.
pub(super) fn initial_target(
    sources: &[VfsPath],
    source_dir: &str,
    target_dir: &str,
    move_: bool,
) -> String {
    let same = crate::platform::files::same_path(source_dir, target_dir);
    let target = match sources {
        [single] if same => name_of(single),
        _ => {
            let mut dir = target_dir.to_string();
            // A provider's folder (a plugin's panel) takes `/`, a disk's the system's separator.
            let separator = if VfsPath::parse(target_dir).as_local().is_some() {
                std::path::MAIN_SEPARATOR
            } else {
                '/'
            };
            if !dir.ends_with(separator) {
                dir.push(separator);
            }
            dir
        }
    };
    quote_target(target, move_)
}

/// A target as the line offers it: quoted when a copy's has `,` or `;` (several destinations would split
/// it) or it has spaces at an end (they go when the line is read: `a ` must not become its sibling `a`).
pub(super) fn quote_target(target: String, move_: bool) -> String {
    if (!move_ && target.contains([',', ';'])) || target != target.trim() {
        format!("\"{target}\"")
    } else {
        target
    }
}

fn name_of(path: &VfsPath) -> String {
    path.file_name().unwrap_or_else(|| path.to_string())
}

#[cfg(test)]
#[path = "transfer_dialog_tests.rs"]
mod tests;
