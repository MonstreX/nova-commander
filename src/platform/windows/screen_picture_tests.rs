use super::*;

/// U10d: the picture fills the monitor where it is of its size, else fitted in its middle, its
/// proportions kept.
#[test]
fn a_picture_is_fitted_in_the_monitors_middle() {
    assert_eq!(fitted((1920, 1080), (1920, 1080)), (0, 0, 1920, 1080));
    assert_eq!(fitted((1000, 1000), (1920, 1080)), (420, 0, 1080, 1080));
    assert_eq!(fitted((400, 100), (1920, 1080)), (0, 300, 1920, 480));
    assert_eq!(fitted((0, 0), (10, 10)), (0, 0, 10, 10));
}

/// Review of U10 B3: a mouse message's buttons and Shift, Ctrl as its `wparam` holds them after it - a
/// button let go is not held, whatever came before - Alt as told, the wheel's turn kept.
#[test]
fn a_mouse_message_tells_the_console_its_buttons_and_keys() {
    let middle = MK_MBUTTON as usize;
    assert_eq!(
        console_mouse(WM_MBUTTONDOWN, middle, false),
        (FROM_LEFT_2ND_BUTTON_PRESSED, 0, 0)
    );
    assert_eq!(console_mouse(WM_MBUTTONUP, 0, false), (0, 0, 0));
    let left_with_ctrl = (MK_LBUTTON | MK_CONTROL) as usize;
    assert_eq!(
        console_mouse(WM_LBUTTONDOWN, left_with_ctrl, true),
        (
            FROM_LEFT_1ST_BUTTON_PRESSED,
            LEFT_CTRL_PRESSED | LEFT_ALT_PRESSED,
            0
        )
    );
    let right = (MK_RBUTTON | MK_SHIFT) as usize;
    assert_eq!(
        console_mouse(WM_RBUTTONDOWN, right, false),
        (RIGHTMOST_BUTTON_PRESSED, SHIFT_PRESSED, 0)
    );
    let wheel_down = 0xFF88_0000_usize;
    assert_eq!(
        console_mouse(WM_MOUSEWHEEL, wheel_down, true),
        (0xFF88_0000, LEFT_ALT_PRESSED, MOUSE_WHEELED)
    );
}

/// Several buttons held at once are all told; a button let go leaves the others held; Shift, Ctrl
/// and Alt together.
#[test]
fn several_buttons_and_keys_are_told_together() {
    let all = (MK_LBUTTON | MK_RBUTTON | MK_MBUTTON) as usize;
    let buttons =
        FROM_LEFT_1ST_BUTTON_PRESSED | RIGHTMOST_BUTTON_PRESSED | FROM_LEFT_2ND_BUTTON_PRESSED;
    assert_eq!(console_mouse(WM_MBUTTONDOWN, all, false), (buttons, 0, 0));
    assert_eq!(
        console_mouse(WM_LBUTTONUP, MK_RBUTTON as usize, false),
        (RIGHTMOST_BUTTON_PRESSED, 0, 0),
        "the right one still held"
    );
    let keys = (MK_SHIFT | MK_CONTROL) as usize;
    assert_eq!(
        console_mouse(WM_RBUTTONUP, keys, true),
        (0, SHIFT_PRESSED | LEFT_CTRL_PRESSED | LEFT_ALT_PRESSED, 0)
    );
}

/// The wheel turned with a button and Shift held: its turn in the high word with the button, the
/// key as for a click; a click's `wparam` high word is no turn.
#[test]
fn the_wheel_keeps_the_buttons_held_with_its_turn() {
    let wheel_up = 0x0078_0000_usize | (MK_LBUTTON | MK_SHIFT) as usize;
    assert_eq!(
        console_mouse(WM_MOUSEWHEEL, wheel_up, false),
        (
            0x0078_0000 | FROM_LEFT_1ST_BUTTON_PRESSED,
            SHIFT_PRESSED,
            MOUSE_WHEELED
        )
    );
    let wheel_with_middle = 0xFF88_0000_usize | MK_MBUTTON as usize;
    assert_eq!(
        console_mouse(WM_MOUSEWHEEL, wheel_with_middle, false),
        (0xFF88_0000 | FROM_LEFT_2ND_BUTTON_PRESSED, 0, MOUSE_WHEELED)
    );
    let click = 0x0078_0000_usize | MK_LBUTTON as usize;
    assert_eq!(
        console_mouse(WM_LBUTTONDOWN, click, false),
        (FROM_LEFT_1ST_BUTTON_PRESSED, 0, 0)
    );
}

/// The window paints anew only for another picture than the one it painted, or for none.
#[test]
fn the_window_paints_again_only_for_another_picture() {
    let show = |generation| {
        *SHOWN.lock().unwrap() = Some(Shown {
            size: (1, 1),
            bgra: Arc::new(vec![0; 4]),
            front: 0,
            generation,
        });
    };
    show(41);
    assert!(changed_since_painted(), "a picture not painted");
    assert!(!changed_since_painted(), "painted already");
    show(42);
    assert!(changed_since_painted(), "the next one");
    assert!(!changed_since_painted());
    *SHOWN.lock().unwrap() = None;
    assert!(changed_since_painted(), "taken away");
    assert!(!changed_since_painted());
}

/// The monitor the program is on has its pixels; the window over it is made at the first picture
/// only.
#[test]
fn the_monitor_has_its_pixels() {
    if let Some((width, height)) = screen_pixels() {
        assert!(width >= 320 && height >= 200, "{width}x{height}");
    }
    assert!(WINDOW.get().is_none(), "no window made by asking");
}
