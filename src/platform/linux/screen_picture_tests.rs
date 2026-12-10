use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey, SmolStr};

use super::*;

/// A wide picture in a tall area: as wide as the area, centred up and down; a tall one the other way.
#[test]
fn the_picture_is_fitted_and_centred() {
    assert_eq!(fitted((200, 100), (100, 100)), (0, 25, 100, 50));
    assert_eq!(fitted((100, 200), (200, 100)), (75, 0, 50, 100));
    assert_eq!(fitted((1920, 1080), (1920, 1080)), (0, 0, 1920, 1080));
    assert_eq!(fitted((0, 0), (10, 10)), (0, 0, 10, 10));
}

/// The window's pixels: the picture's colours as 0RGB where it stands, black around it.
#[test]
fn the_window_is_filled_with_the_picture_and_black() {
    // Two pixels side by side: blue, then red (blue, green, red, a byte).
    let bgra = [255, 0, 0, 0, 0, 0, 255, 0];
    let mut pixels = vec![7_u32; 4 * 4];
    fill(&mut pixels, (4, 4), (2, 1), &bgra);
    let rows: Vec<&[u32]> = pixels.chunks(4).collect();
    assert_eq!(rows[0], [0, 0, 0, 0], "black above");
    assert_eq!(rows[1], [0xff, 0xff, 0xff_0000, 0xff_0000]);
    assert_eq!(rows[2], [0xff, 0xff, 0xff_0000, 0xff_0000]);
    assert_eq!(rows[3], [0, 0, 0, 0], "black below");
    let mut short = vec![7_u32; 4];
    fill(&mut short, (4, 4), (2, 1), &bgra);
    assert!(
        short.iter().all(|&pixel| pixel == 0),
        "a short buffer only blackened"
    );
}

/// The pointer's pixel as the terminal's cell: the window's pixels spread over the cells, the edges
/// kept within them.
#[test]
fn the_pointer_is_at_the_cell_its_pixels_fall_in() {
    assert_eq!(cell_at((0.0, 0.0), (800, 600), (80, 30)), (0, 0));
    assert_eq!(cell_at((15.0, 25.0), (800, 600), (80, 30)), (1, 1));
    assert_eq!(cell_at((799.9, 599.9), (800, 600), (80, 30)), (79, 29));
    assert_eq!(cell_at((-5.0, 9000.0), (800, 600), (80, 30)), (0, 29));
    assert_eq!(cell_at((10.0, 10.0), (0, 0), (0, 0)), (0, 0));
}

/// A wheel's line is a notch at least; a touchpad's pixels gathered into notches.
#[test]
fn the_wheel_turns_in_whole_notches() {
    assert_eq!(whole_notches(0.0), 0);
    assert_eq!(whole_notches(0.3), 1);
    assert_eq!(whole_notches(-0.3), -1);
    assert_eq!(whole_notches(3.0), 3);
    let mut app = App {
        starting: None,
        monitor: None,
        picture: None,
        shown: None,
        held: Held::default(),
        pointer: (0.0, 0.0),
        scrolled: 0.0,
    };
    let pixels = |y| MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(0.0, y));
    assert_eq!(app.notches(pixels(30.0)), 0);
    assert_eq!(app.notches(pixels(30.0)), 1, "60 pixels make one");
    assert_eq!(app.notches(pixels(-100.0)), -2);
}

/// The window's keys as the terminal's: named ones by name, a letter with Ctrl by its place in any
/// layout, the others as typed.
#[test]
fn the_windows_keys_are_named_as_the_terminals() {
    let plain = Held::default();
    let ctrl = Held {
        ctrl: true,
        ..Held::default()
    };
    let none = PhysicalKey::Code(KeyCode::Escape);
    let named = |key| window_key(&Key::Named(key), none, plain);
    assert_eq!(named(NamedKey::ArrowUp), Some(WindowKey::Up));
    assert_eq!(named(NamedKey::PageDown), Some(WindowKey::PageDown));
    assert_eq!(named(NamedKey::F1), Some(WindowKey::F(1)));
    assert_eq!(named(NamedKey::F12), Some(WindowKey::F(12)));
    assert_eq!(named(NamedKey::Escape), Some(WindowKey::Escape));
    assert_eq!(named(NamedKey::Space), Some(WindowKey::Text(" ".into())));
    assert_eq!(named(NamedKey::CapsLock), None);
    let cyrillic = Key::Character(SmolStr::new("с"));
    let place = PhysicalKey::Code(KeyCode::KeyC);
    assert_eq!(
        window_key(&cyrillic, place, ctrl),
        Some(WindowKey::Text("c".into()))
    );
    assert_eq!(
        window_key(&cyrillic, place, plain),
        Some(WindowKey::Text("с".into()))
    );
    assert_eq!(latin_letter(PhysicalKey::Code(KeyCode::Digit1)), None);
    assert_eq!(latin_letter(PhysicalKey::Code(KeyCode::KeyZ)), Some('z'));
}

/// Every named key the window knows, F1..F12 by their numbers.
#[test]
fn every_named_key_has_its_terminal_key() {
    let cases = [
        (NamedKey::ArrowDown, WindowKey::Down),
        (NamedKey::ArrowLeft, WindowKey::Left),
        (NamedKey::ArrowRight, WindowKey::Right),
        (NamedKey::Home, WindowKey::Home),
        (NamedKey::End, WindowKey::End),
        (NamedKey::PageUp, WindowKey::PageUp),
        (NamedKey::Insert, WindowKey::Insert),
        (NamedKey::Delete, WindowKey::Delete),
        (NamedKey::Enter, WindowKey::Enter),
        (NamedKey::Tab, WindowKey::Tab),
        (NamedKey::Backspace, WindowKey::Backspace),
        (NamedKey::F2, WindowKey::F(2)),
        (NamedKey::F5, WindowKey::F(5)),
        (NamedKey::F10, WindowKey::F(10)),
        (NamedKey::F11, WindowKey::F(11)),
    ];
    for (named, expected) in cases {
        assert_eq!(named_key(named), Some(expected), "{named:?}");
    }
    assert_eq!(named_key(NamedKey::F13), None);
    assert_eq!(named_key(NamedKey::Shift), None);
}

/// Ctrl with a key that is no letter: the key as it is (a digit as typed, F5 by name); a key of no
/// name nor text is none.
#[test]
fn ctrl_with_no_letter_keeps_the_key() {
    let ctrl = Held {
        ctrl: true,
        ..Held::default()
    };
    let digit = Key::Character(SmolStr::new("1"));
    assert_eq!(
        window_key(&digit, PhysicalKey::Code(KeyCode::Digit1), ctrl),
        Some(WindowKey::Text("1".into()))
    );
    assert_eq!(
        window_key(
            &Key::Named(NamedKey::F5),
            PhysicalKey::Code(KeyCode::F5),
            ctrl
        ),
        Some(WindowKey::F(5))
    );
    assert_eq!(
        window_key(
            &Key::Dead(None),
            PhysicalKey::Code(KeyCode::Quote),
            Held::default()
        ),
        None
    );
    let nowhere = PhysicalKey::Unidentified(winit::keyboard::NativeKeyCode::Unidentified);
    assert_eq!(latin_letter(nowhere), None);
}

/// winit's modifiers as the terminal's: Shift, Ctrl and Alt; the others not.
#[test]
fn the_modifiers_held_are_shift_ctrl_and_alt() {
    assert_eq!(
        held_of(ModifiersState::SHIFT | ModifiersState::ALT),
        Held {
            shift: true,
            ctrl: false,
            alt: true
        }
    );
    assert_eq!(
        held_of(ModifiersState::CONTROL),
        Held {
            shift: false,
            ctrl: true,
            alt: false
        }
    );
    assert_eq!(held_of(ModifiersState::SUPER), Held::default());
}

/// A picture made larger takes each window pixel from the nearest of its own; one made smaller skips
/// pixels; a picture of no size leaves the window black.
#[test]
fn the_window_takes_the_nearest_pixels() {
    // Blue, green above; red, white below.
    let square = [
        255, 0, 0, 0, 0, 255, 0, 0, //
        0, 0, 255, 0, 255, 255, 255, 0,
    ];
    let mut pixels = vec![7_u32; 16];
    fill(&mut pixels, (4, 4), (2, 2), &square);
    let (blue, green, red, white) = (0xff, 0xff00, 0xff_0000, 0xff_ffff);
    let rows: Vec<&[u32]> = pixels.chunks(4).collect();
    assert_eq!(rows[0], [blue, blue, green, green]);
    assert_eq!(rows[1], [blue, blue, green, green]);
    assert_eq!(rows[2], [red, red, white, white]);
    assert_eq!(rows[3], [red, red, white, white]);

    let line = [1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0];
    let mut half = vec![7_u32; 2];
    fill(&mut half, (2, 1), (4, 1), &line);
    assert_eq!(half, [1, 3]);

    let mut none = vec![7_u32; 4];
    fill(&mut none, (2, 2), (0, 1), &[]);
    assert_eq!(none, [0; 4]);
}

/// A wheel's lines rounded to whole notches; the middle of the window is the middle cell.
#[test]
fn lines_are_rounded_and_the_middle_is_the_middle_cell() {
    assert_eq!(whole_notches(2.6), 3);
    assert_eq!(whole_notches(-2.4), -2);
    assert_eq!(whole_notches(-0.5), -1);
    assert_eq!(cell_at((400.0, 300.0), (800, 600), (80, 30)), (40, 15));
    assert_eq!(fitted((3, 1), (10, 10)), (0, 3, 10, 3));
}
