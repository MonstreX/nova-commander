//! The F9 menu's items as FAR lists them (`far/config.cpp` `ShowMainMenu`), their labels through
//! `msg!` (ADR-0033): the panels' menus, Files, Commands, Options, and FAR's provider modes 6..9.

use super::super::ViewMode;
use super::super::command::{Command, Side};
use super::super::options::OptionsPage;
use super::{Menu, MenuItem};
use crate::lang::{Msg, msg};
use crate::settings::history::List;

pub(super) const fn item(label: Msg, key: &'static str, command: Command) -> MenuItem {
    MenuItem::Item {
        label,
        key,
        command,
    }
}

const SEPARATOR: MenuItem = MenuItem::Separator;

/// The "Left" and "Right" menus differ only in the panel they act on and the drive key.
const fn panel_items(
    side: Side,
    toggle_key: &'static str,
    drive_key: &'static str,
) -> [MenuItem; 15] {
    [
        item(
            msg!(MenuBriefView, "&Brief"),
            "Ctrl+1",
            Command::SetViewMode(side, ViewMode::Brief),
        ),
        item(
            msg!(MenuMediumView, "&Medium"),
            "Ctrl+2",
            Command::SetViewMode(side, ViewMode::Medium),
        ),
        item(
            msg!(MenuFullView, "&Full"),
            "Ctrl+3",
            Command::SetViewMode(side, ViewMode::Full),
        ),
        item(
            msg!(MenuWideView, "&Wide"),
            "Ctrl+4",
            Command::SetViewMode(side, ViewMode::Wide),
        ),
        item(
            msg!(MenuDetailedView, "Detai&led"),
            "Ctrl+5",
            Command::SetViewMode(side, ViewMode::Detailed),
        ),
        item(
            msg!(MenuAlternativeView, "&Alternative full"),
            "Ctrl+0",
            Command::SetViewMode(side, ViewMode::AlternativeFull),
        ),
        SEPARATOR,
        item(
            msg!(MenuInfoPanel, "&Info panel"),
            "Ctrl+L",
            Command::InfoPanel(side),
        ),
        item(
            msg!(MenuTreePanel, "&Tree panel"),
            "Ctrl+T",
            Command::TreePanel(side),
        ),
        item(
            msg!(MenuQuickView, "Quick &view"),
            "Ctrl+Q",
            Command::QuickView(side),
        ),
        SEPARATOR,
        item(
            msg!(MenuSortModes, "&Sort modes"),
            "Ctrl+F12",
            Command::SortMenu(side),
        ),
        item(
            msg!(MenuTogglePanel, "Panel &On/Off"),
            toggle_key,
            Command::TogglePanel(side),
        ),
        item(
            msg!(MenuReread, "&Re-read"),
            "Ctrl+R",
            Command::Reread(side),
        ),
        item(
            msg!(MenuChangeDrive, "&Change drive"),
            drive_key,
            Command::ChangeDrive(side),
        ),
    ]
}

const LEFT_ITEMS: [MenuItem; 15] = panel_items(Side::Left, "Ctrl+F1", "Alt+F1");
const RIGHT_ITEMS: [MenuItem; 15] = panel_items(Side::Right, "Ctrl+F2", "Alt+F2");

const FILES_ITEMS: [MenuItem; 15] = [
    item(msg!(MenuView, "&View"), "F3", Command::View),
    item(msg!(MenuEdit, "&Edit"), "F4", Command::Edit),
    item(msg!(MenuCopy, "&Copy"), "F5", Command::Copy),
    item(msg!(MenuMove, "&Rename or move"), "F6", Command::Move),
    item(msg!(MenuLink, "Lin&k"), "Alt+F6", Command::Link),
    item(
        msg!(MenuCreateFolder, "&Make folder"),
        "F7",
        Command::MakeDir,
    ),
    item(msg!(MenuDelete, "&Delete"), "F8", Command::Delete),
    SEPARATOR,
    item(
        msg!(MenuAttributes, "File &attributes"),
        "Ctrl+A",
        Command::Attributes,
    ),
    item(
        msg!(MenuApplyCommand, "A&pply command"),
        "Ctrl+G",
        Command::Apply,
    ),
    SEPARATOR,
    item(
        msg!(MenuSelectGroup, "Select &group"),
        "Gray +",
        Command::SelectGroup,
    ),
    item(
        msg!(MenuUnselectGroup, "U&nselect group"),
        "Gray -",
        Command::UnselectGroup,
    ),
    item(
        msg!(MenuInvertSelection, "&Invert selection"),
        "Gray *",
        Command::InvertSelection,
    ),
    item(
        msg!(MenuRestoreSelection, "Re&store selection"),
        "Ctrl+M",
        Command::RestoreSelection,
    ),
];

const COMMANDS_ITEMS: [MenuItem; 22] = [
    item(
        msg!(MenuFindFile, "&Find file"),
        "Alt+F7",
        Command::FindFile,
    ),
    item(
        msg!(MenuHistory, "&History"),
        "Alt+F8",
        Command::History(List::Commands),
    ),
    item(
        msg!(MenuVideoMode, "&Video mode"),
        "Alt+F9",
        Command::VideoMode,
    ),
    item(
        msg!(MenuFindFolder, "Fi&nd folder"),
        "Alt+F10",
        Command::FindFolder,
    ),
    item(
        msg!(MenuViewHistory, "File vie&w history"),
        "Alt+F11",
        Command::History(List::Views),
    ),
    item(
        msg!(MenuFoldersHistory, "F&olders history"),
        "Alt+F12",
        Command::History(List::Folders),
    ),
    SEPARATOR,
    item(
        msg!(MenuSwapPanels, "&Swap panels"),
        "Ctrl+U",
        Command::SwapPanels,
    ),
    item(
        msg!(MenuTogglePanels, "&Panels On/Off"),
        "Ctrl+O",
        Command::TogglePanels,
    ),
    item(
        msg!(MenuCompareFolders, "&Compare folders"),
        "",
        Command::CompareFolders,
    ),
    SEPARATOR,
    item(
        msg!(MenuUserMenu, "Edit user &menu"),
        "",
        Command::EditUserMenu,
    ),
    item(
        msg!(MenuFileAssociations, "File &associations"),
        "",
        Command::FileAssociations,
    ),
    item(
        msg!(MenuFolderShortcuts, "Fol&der shortcuts"),
        "",
        Command::FolderShortcuts,
    ),
    item(
        msg!(MenuFilter, "File panel f&ilter"),
        "Ctrl+I",
        Command::Filter,
    ),
    SEPARATOR,
    item(
        msg!(MenuPluginCommands, "Pl&ugin commands"),
        "F11",
        Command::PluginCommands,
    ),
    item(
        msg!(MenuWindowsList, "Sc&reens list"),
        "F12",
        Command::Screens,
    ),
    item(
        msg!(MenuProcessList, "Task &list"),
        "Ctrl+W",
        Command::TaskList,
    ),
    SEPARATOR,
    item(
        msg!(MenuGuestShell, "&Guest shell"),
        "Alt+Shift+T",
        Command::ToggleGuestShell,
    ),
    item(
        msg!(MenuChooseShell, "Choose sh&ell"),
        "",
        Command::ChooseShell,
    ),
];

const OPTIONS_ITEMS: [MenuItem; 25] = [
    item(
        msg!(MenuSystemSettings, "S&ystem settings"),
        "",
        Command::Options(OptionsPage::System),
    ),
    item(
        msg!(MenuPanelSettings, "&Panel settings"),
        "",
        Command::Options(OptionsPage::Panel),
    ),
    // FAR's labels: T is AutoComplete's too, the first of them takes it (FAR hides this one by default).
    item(
        msg!(MenuTreeSettings, "&Tree settings"),
        "",
        Command::Options(OptionsPage::Tree),
    ),
    item(
        msg!(MenuInterface, "&Interface settings"),
        "",
        Command::Options(OptionsPage::Interface),
    ),
    item(msg!(MenuLanguages, "Lan&guages"), "", Command::Languages),
    // FAR's place: after Interface settings and Languages (`config.cpp` `OptionsMenu`).
    item(
        msg!(MenuPluginsConfig, "Pl&ugins configuration"),
        "",
        Command::PluginsConfig,
    ),
    // G is FAR's Languages' (above): this one, the program's own, takes L.
    item(msg!(MenuPlugins, "P&lugins"), "", Command::Plugins),
    item(
        msg!(MenuDialogSettings, "Di&alog settings"),
        "",
        Command::Options(OptionsPage::Dialog),
    ),
    item(
        msg!(MenuVMenuSettings, "Menu settings"),
        "",
        Command::Options(OptionsPage::Menu),
    ),
    item(
        msg!(MenuCmdlineSettings, "&Command line settings"),
        "",
        Command::Options(OptionsPage::CommandLine),
    ),
    item(
        msg!(MenuAutoCompleteSettings, "Au&toComplete settings"),
        "",
        Command::Options(OptionsPage::AutoComplete),
    ),
    item(
        msg!(MenuInfoPanelSettings, "Inf&oPanel settings"),
        "",
        Command::Options(OptionsPage::InfoPanel),
    ),
    item(
        msg!(MenuMaskGroups, "Groups of file mas&ks"),
        "",
        Command::MaskGroups,
    ),
    SEPARATOR,
    item(
        msg!(MenuConfirmation, "Co&nfirmations"),
        "",
        Command::Options(OptionsPage::Confirmations),
    ),
    item(
        msg!(MenuFilePanelModes, "File panel &modes"),
        "",
        Command::PanelModes,
    ),
    item(
        msg!(MenuFolderInfoFiles, "&Folder description files"),
        "",
        Command::DescriptionFiles,
    ),
    SEPARATOR,
    item(
        msg!(MenuViewer, "&Viewer settings"),
        "",
        Command::Options(OptionsPage::Viewer),
    ),
    item(
        msg!(MenuEditor, "&Editor settings"),
        "",
        Command::Options(OptionsPage::Editor),
    ),
    SEPARATOR,
    item(msg!(MenuThemes, "T&hemes"), "", Command::ChooseTheme),
    item(
        msg!(MenuSaveSetup, "&Save setup"),
        "Shift+F9",
        Command::SaveSetup,
    ),
    // The program's own (ADR-0036), after FAR's last item.
    SEPARATOR,
    item(
        msg!(MenuCheckUpdates, "Check for up&dates"),
        "",
        Command::CheckUpdates,
    ),
];

pub const MENUS: [Menu; 5] = [
    Menu {
        title: msg!(MenuLeftTitle, "&Left"),
        items: &LEFT_ITEMS,
    },
    Menu {
        title: msg!(MenuFilesTitle, "&Files"),
        items: &FILES_ITEMS,
    },
    Menu {
        title: msg!(MenuCommandsTitle, "&Commands"),
        items: &COMMANDS_ITEMS,
    },
    Menu {
        title: msg!(MenuOptionsTitle, "&Options"),
        items: &OPTIONS_ITEMS,
    },
    Menu {
        title: msg!(MenuRightTitle, "&Right"),
        items: &RIGHT_ITEMS,
    },
];

/// FAR's names of its modes 6..9 (`MMenuDizView` ...) and their keys.
pub(super) const PROVIDER_MODES: [(Msg, &str); 4] = [
    (msg!(MenuDizView, "&Descriptions"), "Ctrl+6"),
    (msg!(MenuLongDizView, "Lon&g descriptions"), "Ctrl+7"),
    (msg!(MenuOwnersView, "File own&ers"), "Ctrl+8"),
    (msg!(MenuLinksView, "File lin&ks"), "Ctrl+9"),
];
