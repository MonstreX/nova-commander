//! The user's own shells for the guest (Options > Command line settings > Shells).

use serde::{Deserialize, Serialize};

/// One of the user's own shells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserShell {
    pub name: String,
    pub program: String,
    #[serde(default)]
    pub arguments: String,
    /// How it speaks: cmd | powershell | msys | wsl.
    #[serde(rename = "type", default)]
    pub kind: String,
}
