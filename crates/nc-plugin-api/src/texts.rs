//! A plugin's texts in the language chosen (ADR-0033, API 12): what [`NcHost::texts`](crate::NcHost::texts)
//! answers.

use crate::NcStr;

/// A text of a plugin's language file: its key and the language's text.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NcText {
    pub key: NcStr,
    pub text: NcStr,
}
