//! The plugin's settings under Integrity Checker's names (`LoadSettings`), its defaults; the
//! configuration dialog (`ConfigureW`): its items in Integrity Checker's order, saved by OK.

use nc_plugin_sdk::{Closed, CodePage, Dialog, DialogItem, Host, Msg, msg, shown_width};

use crate::algorithm::{ALL, Algorithm};

/// The plugin's title, its menu's and its messages'.
pub const TITLE: Msg = msg!(Title, "Checksums");

/// Where Generate puts the sums (`HashOutputTargets`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// One list, named in the dialog.
    Single,
    /// A list beside each file.
    Separate,
    /// A list in each folder, `hashlist.<ext>`.
    Folders,
    /// On the screen.
    Display,
}

/// The outputs in the dialogs' order.
pub const OUTPUTS: [Output; 4] = [
    Output::Single,
    Output::Separate,
    Output::Folders,
    Output::Display,
];

/// A list's code page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListPage {
    Utf8,
    Ansi,
    Oem,
}

/// The code pages in the dialogs' order.
pub const PAGES: [ListPage; 3] = [ListPage::Utf8, ListPage::Ansi, ListPage::Oem];

impl ListPage {
    pub fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Ansi => "ANSI",
            Self::Oem => "OEM",
        }
    }

    /// The host's page; none for UTF-8 (the plugin's own text).
    pub fn host_page(self) -> Option<CodePage> {
        match self {
            Self::Utf8 => None,
            Self::Ansi => Some(CodePage::Ansi),
            Self::Oem => Some(CodePage::Oem),
        }
    }
}

/// The settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub algorithm: Algorithm,
    pub compare_algorithm: Algorithm,
    pub remember_last: bool,
    pub output: Output,
    pub use_prefix: bool,
    pub prefix: String,
    pub confirm_abort: bool,
    pub clear_selection: bool,
    pub auto_extension: bool,
    pub uppercase: bool,
    pub page: ListPage,
}

impl Default for Settings {
    /// Integrity Checker's.
    fn default() -> Self {
        Self {
            algorithm: Algorithm::Md5,
            compare_algorithm: Algorithm::Sha1,
            remember_last: false,
            output: Output::Single,
            use_prefix: true,
            prefix: "check".to_string(),
            confirm_abort: true,
            clear_selection: true,
            auto_extension: true,
            uppercase: false,
            page: ListPage::Utf8,
        }
    }
}

/// The item `at` of `list`, the first when it is not there.
fn nth<T: Copy>(list: &[T], at: i64) -> T {
    usize::try_from(at)
        .ok()
        .and_then(|at| list.get(at).copied())
        .unwrap_or(list[0])
}

/// A count of a list's place.
fn place(at: usize) -> i64 {
    i64::try_from(at).unwrap_or(0)
}

impl Settings {
    pub fn load(host: &Host) -> Self {
        let default = Self::default();
        let algorithm = |key: &str, default: Algorithm| {
            (host.setting(key).as_deref())
                .and_then(Algorithm::by_name)
                .unwrap_or(default)
        };
        let on = |key: &str, default: bool| host.bool_setting(key, default);
        let prefix = host
            .setting("Prefix")
            .filter(|prefix| !prefix.trim().is_empty());
        Self {
            algorithm: algorithm("DefaultHash", default.algorithm),
            compare_algorithm: algorithm("DefaultCompareHash", default.compare_algorithm),
            remember_last: on("RememberLastAlgorithm", default.remember_last),
            output: nth(&OUTPUTS, host.int_setting("DefaultOutput", 0)),
            use_prefix: on("UsePrefix", default.use_prefix),
            prefix: prefix.unwrap_or(default.prefix),
            confirm_abort: on("ConfirmAbort", default.confirm_abort),
            clear_selection: on("ClearSelection", default.clear_selection),
            auto_extension: on("AutoExtension", default.auto_extension),
            uppercase: on("HashInUppercase", default.uppercase),
            page: nth(&PAGES, host.int_setting("DefaultListCodepage", 0)),
        }
    }

    pub fn save(&self, host: &Host) {
        host.set_setting("DefaultHash", self.algorithm.name());
        host.set_setting("DefaultCompareHash", self.compare_algorithm.name());
        host.set_bool("RememberLastAlgorithm", self.remember_last);
        let output = OUTPUTS.iter().position(|one| *one == self.output);
        host.set_int("DefaultOutput", place(output.unwrap_or(0)));
        host.set_bool("UsePrefix", self.use_prefix);
        host.set_setting("Prefix", &self.prefix);
        host.set_bool("ConfirmAbort", self.confirm_abort);
        host.set_bool("ClearSelection", self.clear_selection);
        host.set_bool("AutoExtension", self.auto_extension);
        host.set_bool("HashInUppercase", self.uppercase);
        let page = PAGES.iter().position(|one| *one == self.page);
        host.set_int("DefaultListCodepage", place(page.unwrap_or(0)));
    }

    /// The prefix the command line takes, none when it is off.
    pub fn prefixes(&self) -> Vec<String> {
        match self.use_prefix {
            true => vec![self.prefix.trim().to_string()],
            false => Vec::new(),
        }
    }
}

/// The output's name in a list.
pub fn output_name(output: Output) -> &'static str {
    match output {
        Output::Single => msg!(OutputSingle, "Single File").text(),
        Output::Separate => msg!(OutputSeparate, "Separate hash files").text(),
        Output::Folders => msg!(OutputFolders, "Directory hash files").text(),
        Output::Display => msg!(OutputDisplay, "Display").text(),
    }
}

/// The configuration dialog's items by index.
pub mod item {
    pub const ALGORITHM: usize = 1;
    pub const REMEMBER: usize = 2;
    pub const OUTPUT: usize = 5;
    pub const USE_PREFIX: usize = 7;
    pub const PREFIX: usize = 8;
    pub const CONFIRM_ABORT: usize = 9;
    pub const CLEAR_SELECTION: usize = 10;
    pub const AUTO_EXTENSION: usize = 11;
    pub const UPPERCASE: usize = 12;
    pub const PAGE: usize = 14;
    pub const OK: usize = 16;
}

/// A check box at `y`.
fn check(label: &str, on: bool, y: i32) -> DialogItem {
    DialogItem::check(label, on).at(5, y, 5 + shown_width(label) + 4, y)
}

/// The configuration dialog (Integrity Checker's `ConfigureW`): its frame the program's, the items
/// inside it at their places, widened to the labels of the language shown.
pub fn dialog(settings: &Settings) -> Dialog {
    let names: Vec<&str> = ALL.iter().map(|one| one.name()).collect();
    let outputs: Vec<&str> = OUTPUTS.iter().map(|one| output_name(*one)).collect();
    let pages: Vec<&str> = PAGES.iter().map(|one| one.name()).collect();
    let line = |y: i32| DialogItem::separator().at(-1, y, -1, y);
    let page_label = msg!(DefaultPage, "Default hashlist codepage").text();
    let page_at = 5 + shown_width(page_label) + 1;
    let output_at = (OUTPUTS.iter()).position(|one| *one == settings.output);
    let page = PAGES.iter().position(|one| *one == settings.page);
    let mut items = vec![
        DialogItem::text(msg!(DefaultAlgorithm, "Default algorithm").text()).at(5, 2, 40, 2),
        DialogItem::list(&names, settings.algorithm.index()).at(5, 3, 20, 3),
        check(
            msg!(RememberLast, "&Remember last used algorithm").text(),
            settings.remember_last,
            4,
        ),
        line(5),
        DialogItem::text(msg!(DefaultOutput, "Default output to").text()).at(5, 6, 40, 6),
        DialogItem::list(&outputs, output_at.unwrap_or(0)).at(5, 7, 33, 7),
        line(8),
        check(
            msg!(UsePrefix, "Use &prefix").text(),
            settings.use_prefix,
            9,
        ),
        DialogItem::edit(&settings.prefix).at(9, 10, 24, 10),
        check(
            msg!(ConfirmAbort, "Confirm &abort").text(),
            settings.confirm_abort,
            11,
        ),
        check(
            msg!(ClearSelection, "Clear &selection on complete").text(),
            settings.clear_selection,
            12,
        ),
        check(
            msg!(AutoExtension, "Automatic hashlist &extension").text(),
            settings.auto_extension,
            13,
        ),
        check(
            msg!(Uppercase, "Save hashes in &uppercase").text(),
            settings.uppercase,
            14,
        ),
        DialogItem::text(page_label).at(5, 15, page_at - 1, 15),
        DialogItem::list(&pages, page.unwrap_or(0)).at(page_at, 15, page_at + 8, 15),
        line(16),
    ];
    items.extend(DialogItem::ok_cancel(
        msg!(Ok, "OK").text(),
        msg!(Cancel, "Cancel").text(),
        17,
    ));
    let dialog = Dialog::new(msg!(Configuration, "Configuration").text(), items);
    dialog.size(52, 20).help("Config").fit_texts()
}

/// The settings the dialog closed by OK gives, `old` the others; none for Cancel or Esc.
pub fn from_dialog(old: &Settings, closed: &Closed) -> Option<Settings> {
    if closed.button != Some(item::OK) {
        return None;
    }
    let value = |at: usize| closed.values.get(at);
    let on = |at: usize| value(at).is_some_and(|value| value.checked());
    let chosen = |at: usize| value(at).map_or(0, |value| i64::from(value.state));
    let prefix = value(item::PREFIX).map(|value| value.text.trim().to_string());
    Some(Settings {
        algorithm: nth(&ALL, chosen(item::ALGORITHM)),
        compare_algorithm: old.compare_algorithm,
        remember_last: on(item::REMEMBER),
        output: nth(&OUTPUTS, chosen(item::OUTPUT)),
        use_prefix: on(item::USE_PREFIX),
        prefix: prefix
            .filter(|prefix| !prefix.is_empty())
            .unwrap_or_else(|| old.prefix.clone()),
        confirm_abort: on(item::CONFIRM_ABORT),
        clear_selection: on(item::CLEAR_SELECTION),
        auto_extension: on(item::AUTO_EXTENSION),
        uppercase: on(item::UPPERCASE),
        page: nth(&PAGES, chosen(item::PAGE)),
    })
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
