//! Alt+F9 in a terminal (far2l's `ToggleVideoMode`): far2l asks its own terminal through its
//! extensions to maximize its window or restore it; this program asks any terminal by xterm's window
//! operation (`CSI 9 ; 1 t` maximize, `CSI 9 ; 0 t` restore), which terminals that do not take it
//! ignore. Whether it is maximized is kept here: a terminal does not say.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

static MAXIMIZED: AtomicBool = AtomicBool::new(false);

/// Alt+F9: the terminal's window maximized, or restored.
pub fn toggle_console_maximized() {
    let maximize = !MAXIMIZED.fetch_xor(true, Ordering::Relaxed);
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b[9;{}t", u8::from(maximize));
    let _ = out.flush();
}
