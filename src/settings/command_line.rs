//! FAR's Options > "Command line settings" (`CmdlineSettings`), flat keys as the others.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CommandLineSettings {
    /// FAR's `CmdLine.EditBlock`: a selected block stays while the line is edited.
    #[serde(rename = "commandLine.persistentBlocks")]
    pub persistent_blocks: bool,
    /// FAR's `CmdLine.DelRemovesBlocks`.
    #[serde(rename = "commandLine.delRemovesBlocks")]
    pub del_removes_blocks: bool,
    /// FAR's `CmdLine.AutoComplete`: the list comes up while typing (by Ctrl+Space always).
    #[serde(rename = "commandLine.autoComplete")]
    pub auto_complete: bool,
    /// FAR's `CmdLine.UsePromptFormat` and `PromptFormat` (`app::prompt`).
    #[serde(rename = "commandLine.usePromptFormat")]
    pub use_prompt_format: bool,
    #[serde(rename = "commandLine.promptFormat")]
    pub prompt_format: String,
    /// FAR's `Exec.UseHomeDir` and `HomeDir`: where `cd ~` goes (Windows; a POSIX shell knows its own).
    #[serde(rename = "commandLine.useHomeFolder")]
    pub use_home_folder: bool,
    #[serde(rename = "commandLine.homeFolder")]
    pub home_folder: String,
}

impl Default for CommandLineSettings {
    fn default() -> Self {
        Self {
            persistent_blocks: false,
            del_removes_blocks: true,
            auto_complete: true,
            use_prompt_format: false,
            prompt_format: crate::platform::process::PROMPT_FORMAT.to_string(),
            use_home_folder: true,
            home_folder: format!("%{}%", crate::terminal::HOME_VARIABLE),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::settings::Settings;

    #[test]
    fn the_settings_are_flat_keys_with_fars_defaults() {
        let read: Settings =
            serde_json::from_str(r#"{"commandLine.persistentBlocks": true}"#).unwrap();
        let line = &read.command_line;
        assert!(line.persistent_blocks && line.del_removes_blocks && line.auto_complete);
        assert!(!line.use_prompt_format && line.use_home_folder);
        assert!(!read.other.contains_key("commandLine.persistentBlocks"));
        let written = serde_json::to_value(&read).unwrap();
        assert_eq!(written["commandLine.persistentBlocks"], true);
    }
}
