//! LookDBF's configuration (`Configure`, `GetConfig`): the coding a table opens in, record numbers,
//! the export's separator, the template saved on closing, the search's masks, the date and date-time
//! formats for showing, editing and exporting, the second code page and the memo extension pairs. Kept
//! in the plugin's settings under LookDBF's own value names.

use crate::dates::DateFormat;
use crate::memo::DEFAULT_PAIRS;
use crate::value::Formats;

/// LookDBF's export separator by default (`DefExpSep`, the OEM box line).
pub const DEFAULT_SEPARATOR: &str = "│";

/// The plugin's configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// "Default coding": Windows' (else DOS').
    pub win: bool,
    /// "Show records numbers".
    pub line_nums: bool,
    /// "Export separator": a character or two hex digits.
    pub separator: String,
    /// "Autosave template".
    pub autosave: bool,
    /// "Masking characters": one character, any run.
    pub masks: [char; 2],
    /// The formats values are shown in.
    pub view: Formats,
    /// The formats values are edited and conditions typed in.
    pub input: Formats,
    /// The export's formats.
    pub export: Formats,
    /// "Table": the second code page (0: the system's Windows page).
    pub table: u32,
    /// "Memo": the table and memo extension pairs.
    pub memo: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            win: true,
            line_nums: false,
            separator: DEFAULT_SEPARATOR.to_string(),
            autosave: false,
            masks: ['?', '%'],
            view: Formats::default(),
            input: Formats::default(),
            export: Formats::default(),
            table: 0,
            memo: DEFAULT_PAIRS.to_string(),
        }
    }
}

/// The value names of the formats: date and date-time, for showing, editing and exporting.
const FORMATS: [(&str, &str); 3] = [
    ("D_fmt_V", "T_fmt_V"),
    ("D_fmt", "T_fmt"),
    ("D_fmt_E", "T_fmt_E"),
];

impl Config {
    /// The configuration from the values `get` gives (LookDBF's defaults for those missing or wrong).
    pub fn load(get: &dyn Fn(&str) -> Option<String>) -> Self {
        let mut config = Self::default();
        let flag = |key: &str, default: bool| match get(key).as_deref().map(str::trim) {
            Some("0") => false,
            Some(text) if !text.is_empty() => true,
            _ => default,
        };
        config.win = flag("CodeDefault", config.win);
        config.line_nums = flag("ShowRecNum", config.line_nums);
        config.autosave = flag("AutoSave", config.autosave);
        if let Some(separator) = get("ExpSep").filter(|text| !text.is_empty()) {
            config.separator = separator.chars().take(2).collect();
        }
        config.masks = masks_of(get("MaskChar").as_deref().unwrap_or(""));
        let format = |key: &str, kept: &DateFormat| {
            get(key)
                .filter(|text| !text.trim().is_empty())
                .map_or_else(|| kept.clone(), |text| DateFormat::parse(text.trim()))
        };
        let [view, input, export] = FORMATS.map(|(date, time)| {
            let kept = Formats::default();
            Formats {
                date: format(date, &kept.date),
                time: format(time, &kept.time),
            }
        });
        (config.view, config.input, config.export) = (view, input, export);
        config.table = get("CodeTable")
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(0);
        if let Some(memo) = get("MemExt") {
            config.memo = memo.to_uppercase();
        }
        config
    }

    /// The configuration written through `set`.
    pub fn save(&self, set: &mut dyn FnMut(&str, &str)) {
        let flag = |on: bool| if on { "1" } else { "0" };
        set("CodeDefault", flag(self.win));
        set("ShowRecNum", flag(self.line_nums));
        set("AutoSave", flag(self.autosave));
        set("ExpSep", &self.separator);
        set("MaskChar", &self.masks.iter().collect::<String>());
        let formats = [&self.view, &self.input, &self.export];
        for ((date, time), formats) in FORMATS.iter().zip(formats) {
            set(date, &formats.date.source());
            set(time, &formats.time.source());
        }
        set("CodeTable", &self.table.to_string());
        set("MemExt", &self.memo);
    }
}

/// The masks of `text` as LookDBF takes them: `?` and `%` for those missing.
pub fn masks_of(text: &str) -> [char; 2] {
    let mut chars = text.chars();
    let single = chars.next().unwrap_or('?');
    let multi = chars.next().unwrap_or('%');
    [single, multi]
}

/// The separator typed as LookDBF keeps it: its own when empty or the box line's code `B3`, two
/// characters at most.
pub fn separator_of(text: &str) -> String {
    let text: String = text.chars().take(2).collect();
    if text.trim().is_empty() || text.eq_ignore_ascii_case("b3") {
        DEFAULT_SEPARATOR.to_string()
    } else {
        text
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
