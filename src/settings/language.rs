//! The interface's and the help's languages (ADR-0033; FAR's `Language.Main`, `Language.Help`): a
//! language's name as its file's header gives it; none named, the program's first start takes
//! English, as FAR (`lang::start`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LanguageSettings {
    #[serde(rename = "language.main")]
    pub main: String,
    #[serde(rename = "language.help")]
    pub help: String,
}

#[cfg(test)]
mod tests {
    use crate::settings::Settings;

    #[test]
    fn the_languages_are_flat_keys_none_named_at_first() {
        assert_eq!(Settings::default().language.main, "");
        let read: Settings = serde_json::from_str(r#"{"language.main": "Russian"}"#).unwrap();
        assert_eq!(
            (read.language.main.as_str(), read.language.help.as_str()),
            ("Russian", "")
        );
        assert!(!read.other.contains_key("language.main"));
        let written = serde_json::to_value(&read).unwrap();
        assert_eq!(written["language.help"], "");
    }
}
