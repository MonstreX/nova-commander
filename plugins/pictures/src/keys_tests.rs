use super::*;

#[test]
fn the_window_closes_by_picture_views_keys() {
    assert_eq!(act("Esc"), Act::Close);
    assert_eq!(act("F10"), Act::Close);
    assert_eq!(act("F3"), Act::Close);
    assert_eq!(act("Enter"), Act::Close);
    assert_eq!(act("NumEnter"), Act::Close);
}

#[test]
fn the_arrows_scroll() {
    assert_eq!(act("Left"), Act::Scroll(-1, 0));
    assert_eq!(act("Right"), Act::Scroll(1, 0));
    assert_eq!(act("Up"), Act::Scroll(0, -1));
    assert_eq!(act("Down"), Act::Scroll(0, 1));
    assert_eq!(act("Alt+Down"), Act::Scroll(0, 1));
}

#[test]
fn the_grey_keys_zoom() {
    assert_eq!(act("Add"), Act::Zoom(true));
    assert_eq!(act("Subtract"), Act::Zoom(false));
    assert_eq!(act("Alt+Add"), Act::Zoom(true));
    assert_eq!(act("Divide"), Act::Auto);
    assert_eq!(act("Multiply"), Act::Cycle);
    assert_eq!(act("Ctrl+Multiply"), Act::Hundred);
    assert_eq!(act("Shift+Multiply"), Act::Fit);
    assert_eq!(act("Alt+Multiply"), Act::Fill);
    assert_eq!(act("x"), Act::Nothing);
}

#[test]
fn the_typed_signs_zoom_too() {
    assert_eq!(act("+"), Act::Zoom(true));
    assert_eq!(act("-"), Act::Zoom(false));
    assert_eq!(act("/"), Act::Auto);
    assert_eq!(act("*"), Act::Cycle);
    assert_eq!(act("Ctrl+*"), Act::Hundred);
    assert_eq!(act("Alt+*"), Act::Fill);
}

#[test]
fn files_go_by_picture_views_keys() {
    assert_eq!(act("PgDn"), Act::Go(Go::Next, false));
    assert_eq!(act("n"), Act::Go(Go::Next, false));
    assert_eq!(act("]"), Act::Go(Go::Next, false));
    assert_eq!(act("PgUp"), Act::Go(Go::Previous, false));
    assert_eq!(act("BS"), Act::Go(Go::Previous, false));
    assert_eq!(act("B"), Act::Go(Go::Previous, false));
    assert_eq!(act("["), Act::Go(Go::Previous, false));
    assert_eq!(act("Home"), Act::Go(Go::First, false));
    assert_eq!(act("r"), Act::Go(Go::First, false));
    assert_eq!(act("End"), Act::Go(Go::Last, false));
    assert_eq!(act("E"), Act::Go(Go::Last, false));
    assert_eq!(act("Space"), Act::Space(false));
}

#[test]
fn ctrl_goes_by_pages() {
    assert_eq!(act("Ctrl+PgDn"), Act::Go(Go::Next, true));
    assert_eq!(act("Ctrl+PgUp"), Act::Go(Go::Previous, true));
    assert_eq!(act("Ctrl+Home"), Act::Go(Go::First, true));
    assert_eq!(act("Ctrl+End"), Act::Go(Go::Last, true));
    assert_eq!(act("Ctrl+Space"), Act::Space(true));
    assert_eq!(act("7"), Act::Digit(7));
    assert_eq!(act("0"), Act::Digit(0));
    assert_eq!(act("12"), Act::Nothing);
}

#[test]
fn the_other_keys() {
    assert_eq!(act("Alt+F4"), Act::Close);
    assert_eq!(act("Ins"), Act::Mark(true));
    assert_eq!(act("Del"), Act::Mark(false));
    assert_eq!(act("f"), Act::FullScreen);
    assert_eq!(act("F5"), Act::Reload);
    assert_eq!(act("F1"), Act::Help);
    assert_eq!(act("F9"), Act::Configure);
    assert_eq!(act("Alt+Shift+F9"), Act::Configure);
}
