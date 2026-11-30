//! The console input's stubs: the system's times and the layouts' characters (Linux reads the terminal
//! itself: `platform/linux/input.rs`; elsewhere crossterm reads it, `replaced`).

pub fn double_click_time() -> std::time::Duration {
    std::time::Duration::from_millis(500)
}

pub fn wheel_scroll_lines() -> u32 {
    3
}

pub fn wheel_scroll_chars() -> u32 {
    3
}

pub fn keyboard_repeat() -> (std::time::Duration, std::time::Duration) {
    (
        std::time::Duration::from_millis(500),
        std::time::Duration::from_millis(33),
    )
}

pub fn is_altgr_text(_ch: char) -> bool {
    false
}

pub fn key_for_char(_ch: char) -> Option<(char, bool)> {
    None
}
