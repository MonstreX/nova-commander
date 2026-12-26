//! F1's topic of what is in front (ADR-0034, FAR's `SetHelp` and `Message`'s topic): every overlay,
//! dialog and menu names its own through exhaustive matches, so a new one cannot come without an
//! answer - a topic of the help files, or none (FAR has none there, or that area's texts are not
//! written yet, H1c). One with none takes F1 as its own key, as FAR shows nothing there.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::dialog::{ConfirmAction, Dialog, FormAction, InputAction, ListAction};
use crate::app::edit_list::EditListKind;
use crate::app::popup::PopupAction;
use crate::app::transfer_dialog::Operation;
use crate::app::{App, OptionsPage, Overlay, Screen};
use crate::settings::history::List;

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

topics!(
    Contents,
    FastFind,
    PanelCmdSort,
    ErrCannotExecute,
    TreePanel,
    InfoPanel,
    InfoPanelShowMode,
    QViewPanel,
    PanelViewModes,
    SelectFiles,
    LeftRightMenu,
    FilesMenu,
    CmdMenu,
    OptMenu,
    SystemSettings,
    PanelSettings,
    TreeSettings,
    InterfSettings,
    DialogSettings,
    VMenuSettings,
    CmdlineSettings,
    AutoCompleteSettings,
    InfoPanelSettings,
    ConfirmDlg,
    MaskGroupsSettings,
    FolderDiz,
    MakeFolder,
    CopyFiles,
    CopyAskOverwrite,
    HardSymLink,
    FileAttrDlg,
    ApplyCmd,
    ElevationDlg,
    DriveDlg,
    DriveLinks,
    ChangeDriveMode,
    DisconnectDrive,
    FindFile,
    FindFileAdvanced,
    FindFileResult,
    FindFolder,
    Filter,
    FiltersMenu,
    History,
    HistoryViews,
    HistoryFolders,
    TaskList,
    ScrSwitch,
    UserMenu,
    FileAssoc,
    FileAssocModify,
    FolderShortcuts,
    Viewer,
    ViewerMode,
    ViewerGotoPos,
    ViewerSearch,
    Editor,
    EditorSearch,
    FindAllMenu,
    FileOpenCreate,
    FileSaveAs,
    EditorGotoPos,
    EditorReload,
    WarnEditorPath,
    WarnEditorSavedEx,
    CodePagesMenu,
    EditCodePageNameDlg,
    ViewerSettings,
    EditorSettings,
    GuestShell,
    Themes,
    Languages,
    LocationMenu,
    SyntaxHighlighting,
    Plugins,
    PluginCommands,
    PluginsConfig,
    ErrLoadPlugin,
    ErrCopyItSelf,
    Updates,
);

impl App {
    /// F1 in the viewer or the editor (FAR's `FileViewer` / `FileEditor`'s `KEY_F1`).
    pub(in crate::app) fn open_screen_help(&mut self) {
        let topic = match self.screen {
            Screen::Viewer(_) => Topic::Viewer,
            Screen::Editor(_) => Topic::Editor,
            Screen::Panels => self.panels_topic(),
            // Its F1 is its plugin's (ADR-0038).
            Screen::Plugin(_) => return,
        };
        self.open_help(topic.name());
    }

    /// F1 on the panels as a link: a plugin's panel its plugin's contents when it has a help file in
    /// the help's language (FAR's `FileList::PluginPanelHelp`), else [`Self::panels_topic`].
    pub(in crate::app) fn panels_help(&self) -> String {
        let topic = self.panels_topic();
        let place = (topic == Topic::Contents)
            .then(|| self.active_panel().path.provider())
            .flatten()
            .and_then(|plugin| self.plugin_place(plugin))
            .filter(|place| crate::help::open(place, &crate::lang::chosen().help).is_some());
        match place {
            Some(place) => format!(
                "<{}{}>{}",
                place.display(),
                std::path::MAIN_SEPARATOR,
                crate::help::CONTENTS
            ),
            None => topic.name().to_string(),
        }
    }

    /// F1 on the panels: the active panel's topic, else the contents (FAR's `FilePanels::ProcessKey`).
    pub(in crate::app) fn panels_topic(&self) -> Topic {
        if self.tree_is_active() {
            Topic::TreePanel
        } else if self.info_is_active() {
            Topic::InfoPanel
        } else if self.quick_view_is_active() {
            Topic::QViewPanel
        } else {
            Topic::Contents
        }
    }

    /// F1 over an overlay with a topic: the help at it, over the overlay; else the overlay back,
    /// for its own keys.
    pub(in crate::app) fn help_over(&mut self, overlay: Overlay, key: KeyEvent) -> Option<Overlay> {
        let help_key = key.code == KeyCode::F(1) && key.modifiers == KeyModifiers::NONE;
        if !help_key {
            return Some(overlay);
        }
        let link = (self.plugin_help_link(&overlay))
            .or_else(|| overlay_topic(&overlay).map(|topic| topic.name().to_string()));
        match link {
            Some(link) => {
                self.overlay = Some(overlay);
                self.open_help(&link);
                None
            }
            None => Some(overlay),
        }
    }

    /// A plugin's menu's or dialog's own topic (API 13, FAR's `HelpTopic`), a link into its file.
    fn plugin_help_link(&self, overlay: &Overlay) -> Option<String> {
        match overlay {
            Overlay::PluginMenu(menu) => menu.help.clone(),
            Overlay::Dialog(Dialog::Form {
                action: FormAction::Plugin(crate::app::plugins::PluginForm::Dialog),
                ..
            }) => self.plugin_dialog_help(),
            _ => None,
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
            PopupAction::InfoSections => Some(Topic::InfoPanelShowMode),
        },
        Overlay::EditList(list) => match list.kind {
            EditListKind::PanelModes => Some(Topic::PanelViewModes),
            EditListKind::MaskGroups => Some(Topic::MaskGroupsSettings),
            EditListKind::Associations => Some(Topic::FileAssoc),
        },
        Overlay::History(menu) => Some(match menu.list {
            List::Commands => Topic::History,
            List::Views => Topic::HistoryViews,
            List::Folders => Topic::HistoryFolders,
        }),
        // An item's F1 hotkey wins over the help (FAR's `FuncPos` first).
        Overlay::UserMenu(menu) => {
            let f1_item = (menu.level().iter())
                .any(|item| crate::app::user_menu::function_key(&item.hotkey) == Some(1));
            (!f1_item).then_some(Topic::UserMenu)
        }
        Overlay::Shortcuts(_) => Some(Topic::FolderShortcuts),
        Overlay::Filters(_) => Some(Topic::FiltersMenu),
        Overlay::FindResults(_) => Some(Topic::FindFileResult),
        Overlay::FolderTree(_) => Some(Topic::FindFolder),
        // Ctrl+W's list (Windows' windows, Linux's processes) stands in a plugin menu's place.
        Overlay::PluginMenu(menu) => program_menu_topic(menu),
        // The menu bar's menus by their place: Left, Files, Commands, Options, Right.
        Overlay::Menu(state) => Some(match state.menu {
            1 => Topic::FilesMenu,
            2 => Topic::CmdMenu,
            3 => Topic::OptMenu,
            _ => Topic::LeftRightMenu,
        }),
        Overlay::DriveMenu(menu) if menu.links.submenu.is_some() => Some(Topic::DriveLinks),
        // Linux has far2l's location menu in its place.
        Overlay::DriveMenu(_) if crate::platform::volumes::LOCATION_MENU => {
            Some(Topic::LocationMenu)
        }
        Overlay::DriveMenu(_) => Some(Topic::DriveDlg),
        // The help takes F1 itself (how to use it).
        Overlay::Help(_) => None,
    }
}

/// The program's own menus shown as a plugin's menu is: F11's and "Plugins configuration", Ctrl+W's
/// list (Windows' windows, Linux's processes), the viewer's modes and code pages, the editor's "All";
/// a plugin's own menu has its own topic, if any (`App::plugin_help_link`).
fn program_menu_topic(menu: &crate::app::PluginMenu) -> Option<Topic> {
    use crate::app::plugins::MenuKind;
    match menu.kind() {
        // F11's "Plugin commands" and Options' "Plugins configuration" (FAR's `SetHelp`).
        MenuKind::Config => Some(Topic::PluginsConfig),
        MenuKind::Commands => Some(Topic::PluginCommands),
        MenuKind::Tasks | MenuKind::Processes => Some(Topic::TaskList),
        MenuKind::ViewerMode => Some(Topic::ViewerMode),
        MenuKind::CodePages => Some(Topic::CodePagesMenu),
        MenuKind::FoundAll => Some(Topic::FindAllMenu),
        MenuKind::Colorer => Some(Topic::SyntaxHighlighting),
        // The editor's word list has none; a plugin's menu its own, if any.
        MenuKind::Completion | MenuKind::Plugin => None,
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
        ConfirmAction::MakeDirElevated { .. } => Some(Topic::ElevationDlg),
        ConfirmAction::EditNewPath(..) => Some(Topic::WarnEditorPath),
        ConfirmAction::Reedit { .. } => Some(Topic::EditorReload),
        ConfirmAction::UpdatedExit => Some(Topic::Updates),
        // FAR's `FileEditor::SaveFile`: the question on a file changed by another program (R1v D4).
        ConfirmAction::EditorSave(pending)
            if matches!(
                pending.question,
                crate::app::editor::save::SaveQuestion::Changed
            ) =>
        {
            Some(Topic::WarnEditorSavedEx)
        }
        ConfirmAction::Quit
        | ConfirmAction::SaveSetup
        | ConfirmAction::KillTask(_)
        | ConfirmAction::EndProcess(..)
        | ConfirmAction::CloseEditor
        | ConfirmAction::EditorToViewer
        | ConfirmAction::ViewerBytes
        | ConfirmAction::EditReadOnly { .. }
        | ConfirmAction::EditorSave(_)
        | ConfirmAction::StopTransfer(_)
        | ConfirmAction::StopReading
        | ConfirmAction::StopFind
        | ConfirmAction::QuitWithTasks
        | ConfirmAction::QuitNotStopping
        | ConfirmAction::Drive(..)
        | ConfirmAction::DriveLink(..)
        | ConfirmAction::BackToDriveMenu(_)
        | ConfirmAction::BackToDialog(_)
        | ConfirmAction::RetrySkipped(_)
        | ConfirmAction::FolderOrFile(..)
        | ConfirmAction::MakeDirFailed(_)
        | ConfirmAction::LinkTargetMissing(..)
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
        InputAction::DescriptionFiles => Some(Topic::FolderDiz),
        InputAction::ApplyCommand => Some(Topic::ApplyCmd),
        InputAction::VolumeLabel { .. } => None,
    }
}

/// A running copy's question: about an existing file (FAR's `CopyAskOverwrite`, the one offering
/// Rename), a read-only one (`CopyFiles`, copy.cpp's `CopyReadOnlyId`) or the administrator's rights
/// (`ElevationDlg`); the others have none.
fn answer_topic(replies: &[crate::jobs::transfer::Reply]) -> Option<Topic> {
    use crate::jobs::transfer::Answer;
    let has = |answer: Answer| replies.iter().any(|reply| reply.answer == answer);
    if has(Answer::Elevate) {
        Some(Topic::ElevationDlg)
    } else if has(Answer::Rename) {
        Some(Topic::CopyAskOverwrite)
    } else if has(Answer::Overwrite) {
        Some(Topic::CopyFiles)
    } else {
        None
    }
}

/// An Options page's dialog (FAR's `SetHelp` of each settings dialog).
fn options_topic(page: OptionsPage) -> Option<Topic> {
    match page {
        OptionsPage::System => Some(Topic::SystemSettings),
        OptionsPage::Panel => Some(Topic::PanelSettings),
        OptionsPage::Tree => Some(Topic::TreeSettings),
        OptionsPage::Interface => Some(Topic::InterfSettings),
        OptionsPage::Dialog => Some(Topic::DialogSettings),
        OptionsPage::Menu => Some(Topic::VMenuSettings),
        OptionsPage::CommandLine => Some(Topic::CmdlineSettings),
        OptionsPage::AutoComplete => Some(Topic::AutoCompleteSettings),
        OptionsPage::InfoPanel => Some(Topic::InfoPanelSettings),
        OptionsPage::Confirmations => Some(Topic::ConfirmDlg),
        OptionsPage::Viewer | OptionsPage::ViewerLocal => Some(Topic::ViewerSettings),
        OptionsPage::Editor | OptionsPage::EditorLocal => Some(Topic::EditorSettings),
    }
}

fn list_topic(action: &ListAction) -> Option<Topic> {
    match action {
        ListAction::UserShells => Some(Topic::CmdlineSettings),
        ListAction::Screens(_) => Some(Topic::ScrSwitch),
        ListAction::Association(..) => Some(Topic::FileAssoc),
        ListAction::Shell(_) => Some(Topic::GuestShell),
        ListAction::Theme => Some(Topic::Themes),
        ListAction::Language(_) | ListAction::HelpLanguage(_) => Some(Topic::Languages),
        ListAction::Plugins(_) => Some(Topic::Plugins),
    }
}

fn form_topic(action: &FormAction) -> Option<Topic> {
    match action {
        FormAction::Update { .. } => Some(Topic::Updates),
        FormAction::PanelMode(_) => Some(Topic::PanelViewModes),
        FormAction::SelectGroup { .. } => Some(Topic::SelectFiles),
        FormAction::Options(page) => options_topic(*page),
        FormAction::UserShell(_) => Some(Topic::CmdlineSettings),
        FormAction::MaskGroup(_) | FormAction::FindMaskGroup => Some(Topic::MaskGroupsSettings),
        FormAction::MakeDir(_) => Some(Topic::MakeFolder),
        FormAction::Transfer { operation, .. } => Some(match operation {
            Operation::Link => Topic::HardSymLink,
            Operation::Copy | Operation::Move => Topic::CopyFiles,
        }),
        FormAction::Answer { replies, .. } => answer_topic(replies),
        FormAction::DriveColumns { .. } => Some(Topic::ChangeDriveMode),
        FormAction::Disconnect { .. } => Some(Topic::DisconnectDrive),
        FormAction::Attributes(_)
        | FormAction::UnixAttributes(_)
        | FormAction::AttributesMore { .. } => Some(Topic::FileAttrDlg),
        FormAction::EditNew => Some(Topic::FileOpenCreate),
        FormAction::EditorSaveAs => Some(Topic::FileSaveAs),
        FormAction::CodePageName(_) => Some(Topic::EditCodePageNameDlg),
        FormAction::ViewerGoTo => Some(Topic::ViewerGotoPos),
        FormAction::EditorGoTo => Some(Topic::EditorGotoPos),
        FormAction::EditorSearch | FormAction::EditorReplace => Some(Topic::EditorSearch),
        FormAction::ViewerSearch(_) => Some(Topic::ViewerSearch),
        FormAction::FindFile => Some(Topic::FindFile),
        FormAction::FindAdvanced => Some(Topic::FindFileAdvanced),
        FormAction::Filter(_) | FormAction::FilterAttributes { .. } => Some(Topic::Filter),
        FormAction::Association { .. } => Some(Topic::FileAssocModify),
        FormAction::MenuItem(_) => Some(Topic::UserMenu),
        FormAction::FolderShortcut { .. } => Some(Topic::FolderShortcuts),
        FormAction::SudoPassword | FormAction::ReadElevated => Some(Topic::ElevationDlg),
        FormAction::DriveLink(_) => Some(Topic::DriveLinks),
        FormAction::LocationOptions(_) | FormAction::LocationHotkey { .. } => {
            Some(Topic::LocationMenu)
        }
        FormAction::SyntaxHotkey(_)
        | FormAction::EditorSearchWrap { .. }
        | FormAction::EditorReplaceAsk { .. }
        | FormAction::ViewerSearchWrap { .. }
        | FormAction::RenameAnswer { .. }
        | FormAction::Delete { .. }
        | FormAction::AnswerDelete { .. }
        | FormAction::AnswerAttributes { .. }
        | FormAction::MenuInput(_)
        | FormAction::Plugin(_)
        | FormAction::PluginHotkey(_)
        | FormAction::PluginInfo(..)
        | FormAction::DriveRetry { .. }
        | FormAction::EnterFailed { .. }
        | FormAction::NetworkLogin { .. } => None,
    }
}

#[cfg(test)]
#[path = "topics_tests.rs"]
mod tests;
