//! HlfViewer's settings by FAR's names (`ProcessEditorInput`, `EditorKey`, `CheckMaskFile`,
//! `MaskFile`, `Style`) and its "Configure" dialog (FAR's `ConfigureW`, `HlfViewerEng.lng`).

use nc_plugin_sdk::{Dialog, DialogItem, Host, Msg, msg};

/// Its configuration item, the dialog's and its messages' title (FAR's `MTitle`, `MConfig`).
pub const TITLE: Msg = msg!(Title, "HlfViewer");

/// FAR's default key.
const DEFAULT_KEY: &str = "F1";

/// How the help file in the editor is shown (FAR's `Style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// As last saved.
    Saved,
    /// With the changes not saved yet (a copy in a temporary file).
    Modified,
    /// Saved first.
    SaveFirst,
}

/// FAR's options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The editor's key shows the topic (FAR's `ProcessEditorInput`).
    pub process_key: bool,
    /// That key, by the program's name (FAR's `EditorKey`).
    pub key: String,
    /// Only files of `mask` (FAR's `CheckMaskFile`).
    pub check_mask: bool,
    pub mask: String,
    pub style: Style,
}

/// The keys the program names by a word (its `plugins::menu::key_name`).
const NAMED: [&str; 16] = [
    "Space", "Enter", "Esc", "Tab", "BS", "Ins", "Del", "Home", "End", "PgUp", "PgDn", "Up",
    "Down", "Left", "Right", "Apps",
];

/// A key's name as the program names it (`Ctrl+Alt+Shift+` before the key, a function key or a
/// letter with Ctrl or Alt in capitals): typed in another order or case it is still found; empty or
/// a name no key has: FAR's F1.
#[must_use]
pub fn key_name(text: &str) -> String {
    let mut held = [false; 3];
    let mut rest = text.trim();
    loop {
        let lower = rest.to_ascii_lowercase();
        let found = ["ctrl+", "alt+", "shift+"]
            .iter()
            .position(|prefix| lower.starts_with(prefix) && lower.len() > prefix.len());
        let Some(at) = found else {
            break;
        };
        held[at] = true;
        rest = &rest[["ctrl+", "alt+", "shift+"][at].len()..];
    }
    if rest.is_empty() {
        return DEFAULT_KEY.to_string();
    }
    let function = rest.len() > 1
        && rest.starts_with(['f', 'F'])
        && rest[1..]
            .parse::<u8>()
            .is_ok_and(|number| (1..=24).contains(&number));
    // "Ctrl+": the plus is the key.
    let plus = ["ctrl+", "alt+", "shift+"].contains(&rest.to_ascii_lowercase().as_str());
    let single = plus || rest.chars().count() == 1;
    let named = NAMED.iter().find(|named| named.eq_ignore_ascii_case(rest));
    let key = match (function || (single && (held[0] || held[1])), named) {
        (true, _) => rest.to_uppercase(),
        (false, Some(named)) => (*named).to_string(),
        // FAR's `FarNameToInputRecord` failing: F1 (review R1v D10, the key never came).
        (false, None) if !single => return DEFAULT_KEY.to_string(),
        (false, None) => rest.to_string(),
    };
    let mut name = String::new();
    for (on, prefix) in held.iter().zip(["Ctrl+", "Alt+", "Shift+"]) {
        if *on {
            name.push_str(prefix);
        }
    }
    name + &key
}

impl Options {
    /// As kept, FAR's defaults where nothing is.
    #[must_use]
    pub fn read(host: &Host) -> Self {
        Self {
            process_key: host.bool_setting("ProcessEditorInput", true),
            key: key_name(&host.setting("EditorKey").unwrap_or_default()),
            check_mask: host.bool_setting("CheckMaskFile", true),
            mask: host
                .setting("MaskFile")
                .unwrap_or_else(|| "*.hlf".to_string()),
            style: match host.int_setting("Style", 0) {
                1 => Style::Modified,
                2 => Style::SaveFirst,
                _ => Style::Saved,
            },
        }
    }

    /// FAR's `ConfigureW`; true when saved.
    pub fn configure(host: &Host) -> bool {
        let options = Self::read(host);
        let style =
            |label: Msg, which: Style| DialogItem::radio(label.text(), options.style == which);
        let items = vec![
            DialogItem::check(
                msg!(ProcessEditorInput, "Process editor hot&key:").text(),
                options.process_key,
            )
            .at(5, 2, 5, 2),
            DialogItem::check(
                msg!(CheckMaskFile, "&Check by file mask:").text(),
                options.check_mask,
            )
            .at(5, 3, 5, 3),
            DialogItem::edit(&options.key).at(50, 2, 69, 2),
            DialogItem::edit(&options.mask).at(50, 3, 69, 3),
            DialogItem::separator().at(-1, 4, -1, 4),
            DialogItem::text(msg!(Style, "Show the HLF-file opened in the editor:").text())
                .at(5, 5, 69, 5),
            style(msg!(ShowSaved, "Show &last saved file"), Style::Saved)
                .group()
                .at(5, 6, 5, 6),
            style(msg!(ShowModified, "Show &modified file"), Style::Modified).at(5, 7, 5, 7),
            style(
                msg!(SaveAndShow, "&Save and show modified file"),
                Style::SaveFirst,
            )
            .at(5, 8, 5, 8),
            DialogItem::separator().at(-1, 9, -1, 9),
            DialogItem::button(msg!(Save, "Save").text())
                .default_button()
                .at(27, 10, 34, 10)
                .center_group(),
            DialogItem::button(msg!(Cancel, "Cancel").text())
                .at(37, 10, 46, 10)
                .center_group(),
        ];
        let dialog = Dialog::new(TITLE.text(), items).size(75, 13).help("Config");
        let closed = host.dialog(&dialog.fit_texts());
        if closed.button != Some(SAVE) {
            return false;
        }
        let value = |item: usize| closed.values.get(item).cloned().unwrap_or_default();
        host.set_bool("ProcessEditorInput", value(0).checked());
        host.set_bool("CheckMaskFile", value(1).checked());
        host.set_setting("EditorKey", &key_name(&value(2).text));
        host.set_setting("MaskFile", &value(3).text);
        let style = (6..=8).position(|item| value(item).checked()).unwrap_or(0);
        host.set_int("Style", i64::try_from(style).unwrap_or(0));
        true
    }
}

/// The dialog's "Save".
const SAVE: usize = 10;

#[cfg(test)]
#[path = "options_tests.rs"]
mod tests;
