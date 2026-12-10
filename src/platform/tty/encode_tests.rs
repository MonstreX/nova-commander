use std::time::{Duration, Instant};

use super::super::{ESC_WAIT, Parser};
use super::*;
use crate::platform::input::{ConsoleRecord, KeyRecord, MouseKind, MouseRecord, key as vk};

/// What the terminal's parser reads off the bytes: the keys going down and the mouse's records (a
/// lone ESC once its wait is over).
fn parsed(bytes: &[u8]) -> Vec<ConsoleRecord> {
    let mut parser = Parser::new(Duration::from_millis(500));
    let now = Instant::now();
    let mut records = parser.feed(bytes, now);
    records.extend(parser.tick(now + ESC_WAIT + Duration::from_millis(1)));
    records
        .into_iter()
        .filter(|record| !matches!(record, ConsoleRecord::Key(KeyRecord { down: false, .. })))
        .collect()
}

fn key_of(bytes: &[u8]) -> KeyRecord {
    match parsed(bytes).as_slice() {
        [ConsoleRecord::Key(key)] => *key,
        other => panic!("{bytes:?}: {other:?}"),
    }
}

/// ADR-0039: the window's keys come out of the terminal's parser as the keys they were, with their
/// modifiers.
#[test]
fn the_windows_keys_are_read_back_as_they_were() {
    let plain = Held::default();
    let cases = [
        (WindowKey::Up, vk::UP),
        (WindowKey::Down, vk::DOWN),
        (WindowKey::Left, vk::LEFT),
        (WindowKey::Right, vk::RIGHT),
        (WindowKey::Home, vk::HOME),
        (WindowKey::End, vk::END),
        (WindowKey::PageUp, vk::PRIOR),
        (WindowKey::PageDown, vk::NEXT),
        (WindowKey::Insert, vk::INSERT),
        (WindowKey::Delete, vk::DELETE),
        (WindowKey::F(1), vk::F1),
        (WindowKey::F(4), vk::F1 + 3),
        (WindowKey::F(5), vk::F1 + 4),
        (WindowKey::F(9), vk::F1 + 8),
        (WindowKey::F(12), vk::F1 + 11),
        (WindowKey::Enter, vk::RETURN),
        (WindowKey::Escape, vk::ESCAPE),
        (WindowKey::Tab, vk::TAB),
        (WindowKey::Backspace, vk::BACK),
    ];
    for (key, expected) in cases {
        assert_eq!(
            key_of(&key_bytes(&key, plain)).virtual_key,
            expected,
            "{key:?}"
        );
    }
    let ctrl = Held {
        ctrl: true,
        ..Held::default()
    };
    let down = key_of(&key_bytes(&WindowKey::PageDown, ctrl));
    assert_eq!(down.virtual_key, vk::NEXT);
    assert!(down.control.modifiers().ctrl);
    let shift = Held {
        shift: true,
        ..Held::default()
    };
    let f3 = key_of(&key_bytes(&WindowKey::F(3), shift));
    assert_eq!((f3.virtual_key, f3.control.shift), (vk::F1 + 2, true));
    let copy = key_of(&key_bytes(&WindowKey::Text("c".into()), ctrl));
    assert_eq!(copy.virtual_key, u16::from(b'C'));
    assert!(copy.control.modifiers().ctrl);
    let space = key_of(&key_bytes(&WindowKey::Text(" ".into()), plain));
    assert_eq!(space.unit, u16::from(b' '));
    let letter = key_of(&key_bytes(&WindowKey::Text("ж".into()), plain));
    assert_eq!(letter.unit, 0x436);
    assert!(key_bytes(&WindowKey::F(13), plain).is_empty());
}

const SHIFT: Held = Held {
    shift: true,
    ctrl: false,
    alt: false,
};
const CTRL: Held = Held {
    shift: false,
    ctrl: true,
    alt: false,
};
const ALT: Held = Held {
    shift: false,
    ctrl: false,
    alt: true,
};
const ALL: Held = Held {
    shift: true,
    ctrl: true,
    alt: true,
};

/// The key read back: its virtual key and its modifiers.
fn read_back(key: &WindowKey, held: Held) -> (u16, crate::platform::input::Modifiers) {
    let record = key_of(&key_bytes(key, held));
    (record.virtual_key, record.control.modifiers())
}

fn modifiers(held: Held) -> crate::platform::input::Modifiers {
    crate::platform::input::Modifiers {
        shift: held.shift,
        ctrl: held.ctrl,
        alt: held.alt,
    }
}

/// Alt with Enter, Backspace and a letter after an ESC, as xterm sends them; Ctrl and Alt together
/// on a letter.
#[test]
fn alt_comes_back_on_enter_backspace_and_letters() {
    assert_eq!(
        read_back(&WindowKey::Enter, ALT),
        (vk::RETURN, modifiers(ALT))
    );
    assert_eq!(
        read_back(&WindowKey::Backspace, ALT),
        (vk::BACK, modifiers(ALT))
    );
    let letter = key_of(&key_bytes(&WindowKey::Text("x".into()), ALT));
    assert_eq!(
        (letter.virtual_key, letter.unit),
        (u16::from(b'X'), u16::from(b'x'))
    );
    assert_eq!(letter.control.modifiers(), modifiers(ALT));
    let both = Held {
        ctrl: true,
        alt: true,
        shift: false,
    };
    assert_eq!(
        read_back(&WindowKey::Text("v".into()), both),
        (u16::from(b'V'), modifiers(both))
    );
    assert_eq!(
        read_back(&WindowKey::Text("C".into()), CTRL),
        (u16::from(b'C'), modifiers(CTRL)),
        "an upper case letter is Ctrl's too"
    );
}

/// Ctrl with what is not a single letter: as typed, as xterm sends it.
#[test]
fn ctrl_with_no_letter_types_as_it_is() {
    let digit = key_of(&key_bytes(&WindowKey::Text("1".into()), CTRL));
    assert_eq!(
        (digit.virtual_key, digit.unit),
        (u16::from(b'1'), u16::from(b'1'))
    );
    assert!(!digit.control.modifiers().ctrl);
    let two = parsed(&key_bytes(&WindowKey::Text("ab".into()), CTRL));
    let units: Vec<u16> = (two.iter())
        .filter_map(|record| match record {
            ConsoleRecord::Key(key) => Some(key.unit),
            _ => None,
        })
        .collect();
    assert_eq!(units, [u16::from(b'a'), u16::from(b'b')], "{two:?}");
}

/// Shift+Tab is xterm's back tab; Tab with Ctrl alone is Tab.
#[test]
fn shift_tab_is_the_back_tab() {
    assert_eq!(
        read_back(&WindowKey::Tab, SHIFT),
        (vk::TAB, modifiers(SHIFT))
    );
    assert_eq!(
        read_back(&WindowKey::Tab, CTRL),
        (vk::TAB, modifiers(Held::default()))
    );
}

/// F1..F12 and the other named keys with every set of modifiers come back with them.
#[test]
fn function_keys_come_back_with_their_modifiers() {
    for held in [SHIFT, CTRL, ALT, ALL] {
        for number in 1..=12_u8 {
            assert_eq!(
                read_back(&WindowKey::F(number), held),
                (vk::F1 + u16::from(number) - 1, modifiers(held)),
                "F{number} {held:?}"
            );
        }
        for (key, expected) in [
            (WindowKey::Up, vk::UP),
            (WindowKey::End, vk::END),
            (WindowKey::Insert, vk::INSERT),
            (WindowKey::PageUp, vk::PRIOR),
        ] {
            assert_eq!(
                read_back(&key, held),
                (expected, modifiers(held)),
                "{key:?} {held:?}"
            );
        }
    }
}

/// The mouse's modifiers come back in SGR's code: Shift 4, Alt 8, Ctrl 16, with a button or the
/// wheel.
#[test]
fn the_mouses_modifiers_come_back() {
    let mouse = |mouse, held| match parsed(&mouse_bytes(mouse, (1, 1), held)).as_slice() {
        [ConsoleRecord::Mouse(record)] => *record,
        other => panic!("{mouse:?} {held:?}: {other:?}"),
    };
    for held in [SHIFT, CTRL, ALT, ALL] {
        let left = mouse(WindowMouse::Press(WindowButton::Left), held);
        assert_eq!(left.control.modifiers(), modifiers(held), "{held:?}");
        assert!(left.buttons.left && !left.buttons.right && !left.buttons.middle);
        let wheel = mouse(WindowMouse::Wheel(1), held);
        assert_eq!(wheel.control.modifiers(), modifiers(held), "{held:?}");
        assert_eq!(wheel.kind, MouseKind::Wheel(120));
    }
    let right = mouse(WindowMouse::Press(WindowButton::Right), ALT);
    assert!(right.buttons.right && !right.buttons.left);
    let released = mouse(WindowMouse::Release(WindowButton::Left), SHIFT);
    assert!(!released.buttons.any());
    assert_eq!(released.control.modifiers(), modifiers(SHIFT));
}

/// The wheel away from the user: a record a notch, each up; ten notches at most either way.
#[test]
fn the_wheel_up_is_read_back_by_its_notches() {
    let notches = |turn| {
        let records = parsed(&mouse_bytes(
            WindowMouse::Wheel(turn),
            (0, 0),
            Held::default(),
        ));
        (records.iter())
            .map(|record| match record {
                ConsoleRecord::Mouse(MouseRecord {
                    kind: MouseKind::Wheel(delta),
                    ..
                }) => i32::from(*delta) / 120,
                other => panic!("{turn}: {other:?}"),
            })
            .sum::<i32>()
    };
    assert_eq!(notches(1), 1);
    assert_eq!(notches(3), 3);
    assert_eq!(notches(10), 10);
    assert_eq!(notches(11), 10);
    assert_eq!(notches(-1), -1);
    assert_eq!(notches(-11), -10);
    assert_eq!(notches(i32::MIN), -10);
}

/// The window's clicks and wheel as the terminal's mouse records at their cell; the middle button's
/// press and release.
#[test]
fn the_windows_mouse_is_read_back_at_its_cell() {
    let middle = mouse_bytes(
        WindowMouse::Press(WindowButton::Middle),
        (9, 4),
        Held::default(),
    );
    let records = parsed(&middle);
    let [
        ConsoleRecord::Mouse(MouseRecord {
            column,
            row,
            buttons,
            ..
        }),
    ] = records.as_slice()
    else {
        panic!("{records:?}");
    };
    assert_eq!((*column, *row), (9, 4));
    assert!(buttons.middle && !buttons.left);
    let mut both = middle;
    both.extend(mouse_bytes(
        WindowMouse::Release(WindowButton::Middle),
        (9, 4),
        Held::default(),
    ));
    let released = parsed(&both);
    assert!(
        matches!(released.last(), Some(ConsoleRecord::Mouse(MouseRecord { buttons, .. })) if !buttons.any()),
        "{released:?}"
    );
    for (button, left, right) in [
        (WindowButton::Left, true, false),
        (WindowButton::Right, false, true),
    ] {
        let ctrl = Held {
            ctrl: true,
            ..Held::default()
        };
        let pressed = parsed(&mouse_bytes(WindowMouse::Press(button), (2, 3), ctrl));
        assert!(
            matches!(pressed.as_slice(), [ConsoleRecord::Mouse(MouseRecord { column: 2, row: 3, buttons, control, .. })]
                if buttons.left == left && buttons.right == right && control.modifiers().ctrl),
            "{button:?}: {pressed:?}"
        );
    }
    let wheel = parsed(&mouse_bytes(
        WindowMouse::Wheel(-2),
        (0, 0),
        Held::default(),
    ));
    assert_eq!(wheel.len(), 2, "a record a notch: {wheel:?}");
    let absurd = mouse_bytes(WindowMouse::Wheel(i32::MAX), (0, 0), Held::default());
    assert_eq!(parsed(&absurd).len(), 10, "ten notches at most");
    assert!(
        wheel.iter().all(|record| matches!(
            record,
            ConsoleRecord::Mouse(MouseRecord {
                kind: MouseKind::Wheel(delta),
                ..
            }) if *delta < 0
        )),
        "{wheel:?}"
    );
}
