//! FAR's Confirmations of copying and moving (flat keys as the others): `Confirm.Copy`,
//! `Confirm.Move` and `Confirm.Drag`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TransferConfirmations {
    /// FAR's `Confirm.Copy`: a copy asks before replacing an existing file ("Ask" in the copy
    /// dialog); off, it replaces it unasked (FAR's `ShellCopy::ShellCopyFile`).
    #[serde(rename = "confirmations.copy")]
    pub copy: bool,
    /// FAR's `Confirm.Move`: the same for a move.
    #[serde(rename = "confirmations.move")]
    pub move_: bool,
    /// FAR's `Confirm.Drag`: a drop shows the copy or move dialog.
    #[serde(rename = "confirmations.drag")]
    pub drag: bool,
}

impl Default for TransferConfirmations {
    fn default() -> Self {
        Self {
            copy: true,
            move_: true,
            drag: true,
        }
    }
}

impl TransferConfirmations {
    /// Whether a copy (`move_` false) or a move asks about an existing file.
    pub fn overwrite(&self, move_: bool) -> bool {
        if move_ { self.move_ } else { self.copy }
    }
}

#[cfg(test)]
mod tests {
    use crate::settings::Settings;

    #[test]
    fn the_confirmations_are_flat_keys_on_by_default() {
        let read: Settings = serde_json::from_str(r#"{"confirmations.move": false}"#).unwrap();
        let confirm = read.confirm_transfer;
        assert!(confirm.copy && !confirm.move_ && confirm.drag);
        assert!(confirm.overwrite(false) && !confirm.overwrite(true));
        assert!(!read.other.contains_key("confirmations.move"));
        let written = serde_json::to_value(&read).unwrap();
        assert_eq!(written["confirmations.copy"], true);
        assert_eq!(written["confirmations.drag"], true);
    }
}
