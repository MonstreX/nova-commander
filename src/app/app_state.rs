//! `App`'s smaller states (R53): each holds the fields of one concern, so `App` keeps the screen's own.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use super::{InfoSections, MenuState, Side, delete, drive, mask_groups, persist};
use crate::jobs::tasks::TaskId;
use crate::settings::Settings;

/// What the settings give the app's work, as Options last set it.
pub(super) struct Config {
    /// FAR's file associations.
    pub(super) associations: Vec<crate::settings::Association>,
    /// FAR's groups of file masks, in the order of their names.
    pub(super) mask_groups: Vec<crate::settings::MaskGroup>,
    /// FAR's "Disable automatic panel update if object count exceeds" (0: no limit).
    pub(super) auto_update_limit: usize,
    /// FAR's "Network drives autorefresh".
    pub(super) auto_update_remote_drives: bool,
    /// FAR's settings for F8 / Shift+Del.
    pub(super) delete_settings: delete::DeleteSettings,
    /// What the drive menu shows (FAR's `DriveMenuMode`).
    pub(super) drive_columns: crate::vfs::local::DriveColumns,
    /// far2l's location menu's hot keys by place (`drive::location_keys`) and blocks shown.
    pub(super) location_menu: crate::settings::LocationMenuSettings,
    /// far2l's `favorites` file, beside the settings (`drive::locations`).
    pub(super) favorites_file: Option<PathBuf>,
    /// The info panel's names' formats and CD parameters (Options > InfoPanel settings).
    pub(super) info_options: crate::vfs::local::InfoOptions,
    /// FAR's "Folder description files".
    pub(super) description_files: String,
    /// The code page menu's favourites, names and mode (Shift+F8).
    pub(super) code_pages: crate::settings::CodePageSettings,
    pub(super) syntax_types: crate::settings::SyntaxTypeSettings,
    pub(super) viewer_settings: crate::settings::ViewerSettings,
    pub(super) editor_settings: crate::settings::EditorSettings,
}

impl Config {
    pub(super) fn saved(settings: &Settings) -> Self {
        Self {
            associations: settings.associations.clone(),
            mask_groups: mask_groups::restored(&settings.mask_groups),
            auto_update_limit: settings.auto_update_limit,
            auto_update_remote_drives: settings.auto_update_remote_drives,
            delete_settings: delete::DeleteSettings::saved(settings),
            drive_columns: drive::menu::columns_from_ids(&settings.drive_menu),
            location_menu: settings.location_menu.clone(),
            favorites_file: None,
            info_options: persist::info_options(settings),
            description_files: settings.info_panel.description_files.clone(),
            code_pages: settings.code_pages.clone(),
            syntax_types: settings.syntax_types.clone(),
            viewer_settings: settings.viewer.clone(),
            editor_settings: settings.editor.clone(),
        }
    }
}

/// The user screen, the commands in the background, the guest shell and the shells (R7 review E13).
pub struct Terminal {
    /// FAR's user screen, where command lines run (ADR-0006).
    pub user_screen: Option<crate::terminal::UserScreen>,
    /// Commands sent to the background with their user screens (the Screens list).
    pub detached: Vec<super::detached::DetachedCommand>,
    /// Variables set with `set` on the command line; every command gets them.
    pub(super) environment: crate::terminal::Environment,
    /// The guest shell (Alt+Shift+T), started on first use.
    pub guest: Option<crate::terminal::Session>,
    /// Which shell the guest is.
    pub shell: crate::terminal::Shell,
    /// The user's own shells, after the system's in the lists.
    pub user_shells: Vec<crate::terminal::Shell>,
    /// The command line just typed into the guest shell and when: until the shell echoes it, its
    /// screen does not show it yet.
    pub(super) given_input: Option<(String, usize, Instant)>,
}

/// The screen's size and what it shows (R7 review E13): `ui` reads it.
pub struct Layout {
    pub main_view: super::MainView,
    /// Rows the panels are made shorter by to show terminal lines (FAR's Ctrl+Up/Ctrl+Down).
    pub height_decrement: u16,
    /// Columns the left panel is made narrower by (FAR's `WidthDecrement`, Ctrl+Left / Ctrl+Right).
    pub width_decrement: i16,
    /// The key bar is shown (Ctrl+B).
    pub show_key_bar: bool,
    /// Ctrl+O in the viewer or the editor: the user screen until a key (FAR's `ShowBackground`).
    pub backdrop: bool,
    /// The screen's size.
    pub(super) width: u16,
    pub(super) height: u16,
}

/// The work under way: the tasks' side of the screen (the tasks themselves are `App::tasks`), the flags
/// of what runs, the end.
pub(super) struct Work {
    /// The panel whose marks a task takes off as it finishes selected objects; of several
    /// destinations only the last one does (FAR's `FCOPY_COPYLASTTIME`).
    pub(super) task_marks: HashMap<TaskId, Side>,
    /// The count of files and folders in the open question before deleting.
    pub(super) delete_count: Option<delete::QuestionCount>,
    /// The "Set" the drive menu's F4 started: the menu comes back when it ends in front.
    pub(super) attributes_menu: Option<(TaskId, drive::actions::MenuPlace)>,
    /// F10 > Wait: quit once no task runs.
    pub(super) quit_when_idle: bool,
    /// A task ended since the event loop last looked.
    pub(super) task_ended_signal: bool,
    /// When a running task's progress was last drawn (`pumps`).
    pub(super) progress_drawn: Instant,
    /// `sudo`'s questions for the helper's password (Linux).
    pub(super) sudo: super::elevation_question::SudoPasswords,
    /// The panels' questions whether the helper may read a folder denied to them.
    pub(super) reads: super::elevation_question::ReadQuestions,
    /// The window Esc's notice came over when it stopped waiting for work, back after the notice.
    pub(super) stopped_under: Option<super::Overlay>,
    /// A device came or left while work ran: the open drive menu is read again after it.
    pub(super) devices_pending: bool,
    /// Characters pressed and not yet released: tells an Alt code from a key release.
    pub(super) releases: super::keyboard::Releases,
    /// Shift+F9 / Options > Save setup: the caller saves the settings now.
    pub(super) save_requested: bool,
    /// Folders that could not be entered after the panel stopped waiting: shown when no dialog is up,
    /// so the one the user opened meanwhile is not replaced.
    pub(super) late_failures: Vec<(Side, String, std::io::Error)>,
    /// The daily check's newer release, offered once the screen is free (ADR-0036).
    pub(super) daily_update: Option<std::sync::mpsc::Receiver<crate::update::Release>>,
    /// How an update ended, told even after Esc let its window go (its files may have moved).
    pub(super) updated: Option<super::updates::Outcome>,
    /// The program ends.
    pub(super) quit: bool,
}

impl Default for Work {
    fn default() -> Self {
        Self {
            task_marks: HashMap::new(),
            delete_count: None,
            attributes_menu: None,
            quit_when_idle: false,
            task_ended_signal: false,
            progress_drawn: Instant::now(),
            sudo: super::elevation_question::SudoPasswords::default(),
            reads: super::elevation_question::ReadQuestions::default(),
            stopped_under: None,
            devices_pending: false,
            releases: super::keyboard::Releases::default(),
            save_requested: false,
            late_failures: Vec::new(),
            daily_update: None,
            updated: None,
            quit: false,
        }
    }
}

/// What the session keeps for the next time it is asked.
pub(super) struct Remembered {
    /// The folder the panels were last in on each drive (FAR's per-drive current folder), by
    /// [`drive::menu::root_key`].
    pub(super) drive_folders: HashMap<String, PathBuf>,
    /// The submenu of the user's links the drive menu shows (`drive::menu::links`): each number its
    /// place in the one above; empty: the menu itself.
    pub(super) links_path: Vec<usize>,
    /// The link the cursor is to be on when the drive menu comes back.
    pub(super) link_chosen: Option<usize>,
    /// The last mask of the Select/Deselect dialogs (FAR keeps it for the session).
    pub(super) last_mask: String,
    /// The item of the menu bar chosen last (FAR's `LastHItem`, `LastVItem`), for Shift+F10.
    pub(super) last_menu_item: Option<MenuState>,
    /// The info panel's unfolded sections, kept while it is off.
    pub(super) info_sections: InfoSections,
    /// Which panels Ctrl+O shows again (FAR's `m_StateBeforeHide`).
    pub(super) panels_before_hide: [bool; 2],
    /// The help's last search (FAR's shared `SearchReplaceDlgParams` of the help).
    pub(super) help_search: super::viewer::search::SearchParams,
}

impl Remembered {
    pub(super) fn saved(settings: &Settings) -> Self {
        Self {
            drive_folders: HashMap::new(),
            links_path: Vec::new(),
            link_chosen: None,
            last_mask: "*.*".to_string(),
            last_menu_item: None,
            info_sections: persist::info_sections(settings),
            panels_before_hide: [true, true],
            help_search: Default::default(),
        }
    }
}
