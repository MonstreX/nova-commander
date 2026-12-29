//! Settings files of older versions brought up to date as they are read. Settings are saved whole, so
//! a default changed later never reaches a file saved before it: the file's `settings.version`
//! (`Settings::version`) says which steps it still needs.

use serde_json::Value;

/// The key of the version.
const KEY: &str = "settings.version";
/// The version the program writes.
pub const CURRENT: u64 = 2;

/// The settings in `text`, brought up to date.
pub fn read(text: &str) -> serde_json::Result<super::Settings> {
    let mut value = serde_json::from_str(text)?;
    migrate(&mut value);
    serde_json::from_value(value)
}

/// Each step from the file's version on (a file with none is 0), the version made current.
fn migrate(value: &mut Value) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    let version = object.get(KEY).and_then(Value::as_u64).unwrap_or(0);
    if version < 1 {
        // `delete.showTotal` became on by default (the owner) after files were saved with it off.
        object.insert("delete.showTotal".to_string(), Value::Bool(true));
    }
    if version < 2 {
        // The shells of its own the program no longer has (ADR-0044).
        object.remove("terminal.shell");
        object.remove("terminal.userShells");
    }
    // A newer program's file keeps its version: its steps must not run again there (review R1v.7).
    object.insert(KEY.to_string(), Value::from(version.max(CURRENT)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn a_file_with_no_version_takes_the_changed_defaults_and_a_current_one_keeps_its_own() {
        let read = |text: &str| -> Settings { super::read(text).unwrap() };
        let old = read(r#"{"delete.showTotal": false}"#);
        assert!(old.delete_show_total, "the new default");
        assert_eq!(old.version, CURRENT);
        let shells = read(r#"{"settings.version": 1, "terminal.shell": "pwsh"}"#);
        assert!(shells.other.is_empty(), "the shells' settings are gone");
        assert_eq!(shells.version, CURRENT);
        let current = read(r#"{"delete.showTotal": false, "settings.version": 1}"#);
        assert!(!current.delete_show_total, "the user's own");
        assert!(current.other.is_empty());
        let newer = read(r#"{"settings.version": 7}"#);
        assert_eq!(newer.version, 7, "a newer program's file keeps its version");
        let written = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(written[KEY], CURRENT, "a new file is current");
    }
}
