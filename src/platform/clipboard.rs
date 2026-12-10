//! The system clipboard: text (a vertical block's too), files to paste in a file manager (Ctrl+C /
//! Ctrl+X in Explorer) and a picture (a plugin's, U10b).

pub use super::os::{
    clipboard_is_column, clipboard_text, set_clipboard_column_text, set_clipboard_files,
    set_clipboard_picture, set_clipboard_text,
};

/// The system's clipboard looked for ahead, off the screen's thread, as the program starts (Linux: its
/// programs on the PATH; nothing to look for elsewhere).
pub fn choose_ahead() {
    #[cfg(target_os = "linux")]
    super::os::choose_clipboard_ahead();
}
