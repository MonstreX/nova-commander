//! F1's topic of what is in front (ADR-0034, FAR's `SetHelp` and `Message`'s topic): every overlay,
//! dialog and menu names its own through exhaustive matches, so a new one cannot come without an
//! answer - a topic of the help files, or none (FAR has none there, or that area's texts are not
//! written yet, H1c). One with none takes F1 as its own key, as FAR shows nothing there.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::dialog::{ConfirmAction, Dialog, FormAction, InputAction, ListAction};
use crate::app::popup::PopupAction;
use crate::app::{App, Overlay};

macro_rules! topics {
    ($($topic:ident),+ $(,)?) => {
        /// A topic of the program's help files, by FAR's name where the thing is FAR's.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Topic {
            $($topic),+
        }

        impl Topic {
            /// Every topic the program names: each shipped help file has them (the tests).
            #[cfg(test)]
            pub const ALL: &[Self] = &[$(Self::$topic),+];

            /// The topic's name in the help files.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$topic => stringify!($topic)),+
                }
            }
        }
    };
}

topics!(Contents, FastFind, PanelCmdSort, ErrCannotExecute);

impl App {
    /// F1 on the panels: the contents (the panels' own topics come with their area of the help).
    pub(in crate::app) fn panels_topic(&self) -> Topic {
        let _ = self;
        Topic::Contents
    }

    /// F1 over an overlay with a topic: the help at it, over the overlay; else the overlay back,
    /// for its own keys.
    pub(in crate::app) fn help_over(&mut self, overlay: Overlay, key: KeyEvent) -> Option<Overlay> {
        let help_key = key.code == KeyCode::F(1) && key.modifiers == KeyModifiers::NONE;
        match overlay_topic(&overlay) {
            Some(topic) if help_key => {
                self.overlay = Some(overlay);
                self.open_help(topic.name());
                None
            }
            _ => Some(overlay),
        }
    }
}

/// An overlay's topic.
fn overlay_topic(overlay: &Overlay) -> Option<Topic> {
    match overlay {
        Overlay::Dialog(dialog) => dialog_topic(dialog),
        Overlay::QuickSearch(_) => Some(Topic::FastFind),
        Overlay::Popup(popup) => match popup.action {
            PopupAction::Sort(_) => Some(Topic::PanelCmdSort),
            PopupAction::InfoSections => None,
        },
        // The help takes F1 itself (how to use it).
        Overlay::Help(_)
        | Overlay::Menu(_)
        | Overlay::DriveMenu(_)
        | Overlay::History(_)
        | Overlay::UserMenu(_)
        | Overlay::EditList(_)
        | Overlay::Shortcuts(_)
        | Overlay::Filters(_)
        | Overlay::FindResults(_)
        | Overlay::FolderTree(_)
        | Overlay::PluginMenu(_) => None,
    }
}

/// A dialog's topic: a message's own, else its action's.
fn dialog_topic(dialog: &Dialog) -> Option<Topic> {
    match dialog {
        Dialog::Message { topic, .. } => *topic,
        Dialog::Confirm { action, .. } => confirm_topic(action),
        Dialog::Input { action, .. } => input_topic(action),
        Dialog::List { action, .. } => list_topic(action),
        Dialog::Form { action, .. } => form_topic(action),
        Dialog::Counting(_) => None,
    }
}

fn confirm_topic(action: &ConfirmAction) -> Option<Topic> {
    match action {
        ConfirmAction::Quit
        | ConfirmAction::SaveSetup
        | ConfirmAction::EditNewPath(..)
        | ConfirmAction::KillTask(_)
        | ConfirmAction::EndProcess(..)
        | ConfirmAction::CloseEditor
        | ConfirmAction::EditorToViewer
        | ConfirmAction::ViewerBytes
        | ConfirmAction::EditReadOnly { .. }
        | ConfirmAction::Reedit { .. }
        | ConfirmAction::EditorSave(_)
        | ConfirmAction::StopTransfer(_)
        | ConfirmAction::StopReading
        | ConfirmAction::StopFind
        | ConfirmAction::QuitWithTasks
        | ConfirmAction::QuitNotStopping
        | ConfirmAction::Drive(..)
        | ConfirmAction::BackToDriveMenu(_)
        | ConfirmAction::RetrySkipped(_)
        | ConfirmAction::LinkTargetMissing(..)
        | ConfirmAction::MakeDirElevated { .. }
        | ConfirmAction::ClearHistory(_)
        | ConfirmAction::RemoveUserShell(_)
        | ConfirmAction::InsertMenuItem
        | ConfirmAction::RemoveMenuItem
        | ConfirmAction::SaveMenuItem
        | ConfirmAction::ChooseUserMenu
        | ConfirmAction::RemoveAssociation(_)
        | ConfirmAction::RemoveFilter(_)
        | ConfirmAction::RemoveMaskGroup(_)
        | ConfirmAction::RestoreMaskGroups
        | ConfirmAction::SaveShortcut { .. } => None,
    }
}

fn input_topic(action: &InputAction) -> Option<Topic> {
    match action {
        InputAction::ApplyCommand
        | InputAction::VolumeLabel { .. }
        | InputAction::DescriptionFiles => None,
    }
}

fn list_topic(action: &ListAction) -> Option<Topic> {
    match action {
        ListAction::Shell(_)
        | ListAction::Theme
        | ListAction::Language(_)
        | ListAction::HelpLanguage(_)
        | ListAction::Screens(_)
        | ListAction::UserShells
        | ListAction::Plugins(_)
        | ListAction::Association(..) => None,
    }
}

fn form_topic(action: &FormAction) -> Option<Topic> {
    match action {
        FormAction::SudoPassword
        | FormAction::LocationOptions(_)
        | FormAction::EditNew
        | FormAction::EditorSaveAs
        | FormAction::MakeDir(_)
        | FormAction::CodePageName(_)
        | FormAction::SyntaxHotkey(_)
        | FormAction::ViewerGoTo
        | FormAction::EditorGoTo
        | FormAction::EditorSearch
        | FormAction::EditorSearchWrap { .. }
        | FormAction::EditorReplace
        | FormAction::EditorReplaceAsk { .. }
        | FormAction::ViewerSearch(_)
        | FormAction::ViewerSearchWrap { .. }
        | FormAction::Transfer { .. }
        | FormAction::Answer { .. }
        | FormAction::RenameAnswer { .. }
        | FormAction::Delete { .. }
        | FormAction::AnswerDelete { .. }
        | FormAction::DriveColumns { .. }
        | FormAction::Attributes(_)
        | FormAction::UnixAttributes(_)
        | FormAction::AttributesMore { .. }
        | FormAction::AnswerAttributes { .. }
        | FormAction::Options(_)
        | FormAction::UserShell(_)
        | FormAction::MenuItem(_)
        | FormAction::MenuInput(_)
        | FormAction::Association { .. }
        | FormAction::MaskGroup(_)
        | FormAction::FindMaskGroup
        | FormAction::PanelMode(_)
        | FormAction::FindFile
        | FormAction::FindAdvanced
        | FormAction::Filter(_)
        | FormAction::FilterAttributes { .. }
        | FormAction::FolderShortcut { .. }
        | FormAction::Plugin(_)
        | FormAction::PluginHotkey(_)
        | FormAction::LocationHotkey { .. }
        | FormAction::PluginInfo(..)
        | FormAction::SelectGroup { .. }
        | FormAction::DriveRetry { .. }
        | FormAction::Disconnect { .. }
        | FormAction::NetworkLogin { .. } => None,
    }
}

#[cfg(test)]
#[path = "help_topics_tests.rs"]
mod tests;
