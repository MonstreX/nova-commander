use std::time::{Duration, Instant};

use super::{ESC_WAIT, HELD_FOR, Parser};
use crate::platform::input::{
    ConsoleRecord, ControlKeys, KeyRecord, MouseButtons, MouseKind, MouseRecord, TerminalAnswers,
    key as vk,
};

const DOUBLE: Duration = Duration::from_millis(500);

fn parser() -> Parser {
    Parser::new(DOUBLE)
}

fn ctrl() -> ControlKeys {
    ControlKeys {
        left_ctrl: true,
        ..ControlKeys::default()
    }
}

fn alt() -> ControlKeys {
    ControlKeys {
        left_alt: true,
        ..ControlKeys::default()
    }
}

fn shift() -> ControlKeys {
    ControlKeys {
        shift: true,
        ..ControlKeys::default()
    }
}

fn record(down: bool, virtual_key: u16, unit: u16, control: ControlKeys) -> ConsoleRecord {
    ConsoleRecord::Key(KeyRecord {
        down,
        virtual_key,
        unit,
        control,
    })
}

/// A key going down and up.
fn press(virtual_key: u16, unit: u16, control: ControlKeys) -> Vec<ConsoleRecord> {
    vec![
        record(true, virtual_key, unit, control),
        record(false, virtual_key, unit, control),
    ]
}

fn unit(ch: char) -> u16 {
    u16::try_from(u32::from(ch)).expect("in the first plane")
}

fn fed(bytes: &[u8]) -> Vec<ConsoleRecord> {
    parser().feed(bytes, Instant::now())
}

#[test]
fn characters_are_keys_of_the_us_layout() {
    assert_eq!(fed(b"a"), press(0x41, unit('a'), ControlKeys::default()));
    assert_eq!(
        fed(b"A"),
        press(0x41, unit('A'), shift()),
        "upper case with Shift"
    );
    assert_eq!(fed(b"7"), press(0x37, unit('7'), ControlKeys::default()));
    assert_eq!(fed(b"["), press(0xDB, unit('['), ControlKeys::default()));
    assert_eq!(fed(b"!"), press(0, unit('!'), ControlKeys::default()));
}

#[test]
fn control_codes_are_ctrl_with_their_key() {
    assert_eq!(fed(b"\x01"), press(0x41, 0, ctrl()), "Ctrl+A");
    assert_eq!(fed(b"\x1a"), press(0x5A, 0, ctrl()), "Ctrl+Z");
    assert_eq!(fed(b"\x00"), press(0x20, unit(' '), ctrl()), "Ctrl+Space");
    assert_eq!(fed(b"\x1c"), press(0xDC, 0, ctrl()), "Ctrl+\\");
    let plain = ControlKeys::default();
    assert_eq!(fed(b"\x7f"), press(vk::BACK, 0, plain));
    assert_eq!(fed(b"\x08"), press(vk::BACK, 0, plain));
    assert_eq!(fed(b"\t"), press(vk::TAB, 0, plain));
    assert_eq!(fed(b"\r"), press(vk::RETURN, 0, plain));
}

#[test]
fn cursor_keys_come_in_every_form_with_their_modifiers() {
    let plain = ControlKeys::default();
    assert_eq!(fed(b"\x1b[A"), press(vk::UP, 0, plain));
    assert_eq!(fed(b"\x1bOB"), press(vk::DOWN, 0, plain));
    assert_eq!(fed(b"\x1b[1;5C"), press(vk::RIGHT, 0, ctrl()));
    assert_eq!(fed(b"\x1b[5D"), press(vk::LEFT, 0, ctrl()), "the old form");
    assert_eq!(fed(b"\x1b[1;2H"), press(vk::HOME, 0, shift()));
    assert_eq!(fed(b"\x1b[F"), press(vk::END, 0, plain));
    assert_eq!(fed(b"\x1b[E"), press(vk::CLEAR, 0, plain), "the keypad's 5");
    let all = ControlKeys {
        shift: true,
        left_alt: true,
        left_ctrl: true,
        ..ControlKeys::default()
    };
    assert_eq!(fed(b"\x1b[1;8A"), press(vk::UP, 0, all));
}

#[test]
fn function_keys_of_xterm_the_linux_console_and_far2l() {
    let plain = ControlKeys::default();
    let f = |n: u16| vk::F1 + n - 1;
    assert_eq!(fed(b"\x1bOP"), press(f(1), 0, plain));
    assert_eq!(fed(b"\x1bOS"), press(f(4), 0, plain));
    assert_eq!(fed(b"\x1b[1;2P"), press(f(1), 0, shift()));
    assert_eq!(fed(b"\x1b[1;5R"), press(f(3), 0, ctrl()));
    assert_eq!(fed(b"\x1b[15~"), press(f(5), 0, plain));
    assert_eq!(fed(b"\x1b[17~"), press(f(6), 0, plain));
    assert_eq!(fed(b"\x1b[21~"), press(f(10), 0, plain));
    assert_eq!(fed(b"\x1b[24;5~"), press(f(12), 0, ctrl()));
    assert_eq!(fed(b"\x1b[[A"), press(f(1), 0, plain), "the Linux console");
    assert_eq!(fed(b"\x1b[[E"), press(f(5), 0, plain));
    assert_eq!(
        fed(b"\x1b[25~"),
        press(f(1), 0, shift()),
        "far2l's Shift+F1"
    );
    assert_eq!(fed(b"\x1b[34~"), press(f(8), 0, shift()));
    assert_eq!(fed(b"\x1b[55;5~"), press(0x35, 0, ctrl()), "far2l's Ctrl+5");
}

#[test]
fn editing_keys_by_number() {
    let plain = ControlKeys::default();
    assert_eq!(fed(b"\x1b[2~"), press(vk::INSERT, 0, plain));
    assert_eq!(fed(b"\x1b[3;2~"), press(vk::DELETE, 0, shift()));
    assert_eq!(fed(b"\x1b[5~"), press(vk::PRIOR, 0, plain));
    assert_eq!(fed(b"\x1b[6;5~"), press(vk::NEXT, 0, ctrl()));
    assert_eq!(fed(b"\x1b[1~"), press(vk::HOME, 0, plain));
    assert_eq!(fed(b"\x1b[8~"), press(vk::END, 0, plain), "rxvt's End");
    assert_eq!(fed(b"\x1b[Z"), press(vk::TAB, 0, shift()));
}

#[test]
fn the_keypad_in_the_application_mode_types_its_characters() {
    let plain = ControlKeys::default();
    assert_eq!(fed(b"\x1bOk"), press(vk::ADD, unit('+'), plain));
    assert_eq!(fed(b"\x1bOm"), press(vk::SUBTRACT, unit('-'), plain));
    assert_eq!(fed(b"\x1bOj"), press(vk::MULTIPLY, unit('*'), plain));
    assert_eq!(fed(b"\x1bOt"), press(vk::NUMPAD0 + 4, unit('4'), plain));
    assert_eq!(fed(b"\x1bOM"), press(vk::RETURN, 0, plain));
}

#[test]
fn a_lone_esc_is_the_esc_key_once_nothing_follows_in_time() {
    let mut parser = parser();
    let start = Instant::now();
    assert!(parser.feed(b"\x1b", start).is_empty(), "waits for more");
    assert_eq!(parser.deadline(), Some(start + ESC_WAIT));
    assert!(parser.tick(start + ESC_WAIT / 2).is_empty());
    let esc = parser.tick(start + ESC_WAIT);
    assert_eq!(esc, press(vk::ESCAPE, 0, ControlKeys::default()));
    assert_eq!(parser.deadline(), None);
}

#[test]
fn a_sequence_split_between_reads_is_one_key() {
    let mut parser = parser();
    let now = Instant::now();
    assert!(parser.feed(b"\x1b[1;", now).is_empty());
    let up = parser.feed(b"5A", now);
    assert_eq!(up, press(vk::UP, 0, ctrl()));
    let after = now + HELD_FOR;
    assert_eq!(
        parser.tick(after),
        vec![record(false, 0, 0, ControlKeys::default())]
    );
}

#[test]
fn esc_and_a_key_is_alt_with_it() {
    assert_eq!(fed(b"\x1bx"), press(0x58, unit('x'), alt()));
    let alt_shift = ControlKeys {
        shift: true,
        ..alt()
    };
    assert_eq!(fed(b"\x1bX"), press(0x58, unit('X'), alt_shift));
    assert_eq!(
        fed(b"\x1b!"),
        press(0x31, unit('!'), alt_shift),
        "Alt+Shift+1"
    );
    assert_eq!(
        fed(b"\x1b)"),
        press(0x30, unit(')'), alt_shift),
        "Alt+Shift+0"
    );
    assert_eq!(fed(b"\x1b\r"), press(vk::RETURN, 0, alt()));
    assert_eq!(fed(b"\x1b\x7f"), press(vk::BACK, 0, alt()));
    assert_eq!(
        fed(b"\x1b\x1b[A"),
        press(vk::UP, 0, alt()),
        "ESC ESC and a key"
    );
    let cyrillic = "\x1bж".as_bytes();
    assert_eq!(fed(cyrillic), press(0, unit('ж'), alt()));
}

#[test]
fn the_start_of_a_sequence_left_alone_is_what_it_says() {
    let start = Instant::now();
    let mut parser = parser();
    parser.feed(b"\x1b[", start);
    let alt_bracket = parser.tick(start + ESC_WAIT);
    assert_eq!(alt_bracket, press(0xDB, unit('['), alt()));
    parser.feed(b"\x1bO", start);
    let alt_o = parser.tick(start + ESC_WAIT);
    let alt_shift = ControlKeys {
        shift: true,
        ..alt()
    };
    assert_eq!(alt_o, press(0x4F, unit('O'), alt_shift));
    parser.feed(b"\x1b\x1b", start);
    let esc = parser.tick(start + ESC_WAIT);
    assert_eq!(esc, press(vk::ESCAPE, 0, ControlKeys::default()));
    // An unfinished sequence: Esc, then the rest as typed.
    parser.feed(b"\x1b[1;", start);
    let mut rest = press(vk::ESCAPE, 0, ControlKeys::default());
    rest.extend(press(0xDB, unit('['), ControlKeys::default()));
    rest.extend(press(0x31, unit('1'), ControlKeys::default()));
    rest.extend(press(0xBA, unit(';'), ControlKeys::default()));
    assert_eq!(parser.tick(start + ESC_WAIT), rest);
}

#[test]
fn ss3_with_another_byte_is_alt_shift_o() {
    let alt_shift = ControlKeys {
        shift: true,
        ..alt()
    };
    let mut both = press(0x4F, unit('O'), alt_shift);
    both.extend(press(0x5A, unit('z'), ControlKeys::default()));
    assert_eq!(fed(b"\x1bOz"), both);
}

#[test]
fn characters_of_several_bytes_even_split() {
    assert_eq!(
        fed("ж".as_bytes()),
        press(0, unit('ж'), ControlKeys::default())
    );
    let mut parser = parser();
    let now = Instant::now();
    let bytes = "€".as_bytes();
    assert!(parser.feed(&bytes[..1], now).is_empty());
    assert_eq!(
        parser.feed(&bytes[1..], now),
        press(0, unit('€'), ControlKeys::default())
    );
    let mut units = [0_u16; 2];
    let pair = '😀'.encode_utf16(&mut units);
    let plain = ControlKeys::default();
    let emoji = vec![
        record(true, 0, pair[0], plain),
        record(true, 0, pair[1], plain),
        record(false, 0, pair[1], plain),
    ];
    assert_eq!(fed("😀".as_bytes()), emoji);
    assert!(fed(b"\xff").is_empty(), "a byte of no character is dropped");
}

#[test]
fn sequences_of_no_use_are_skipped_whole() {
    let a = press(0x41, unit('a'), ControlKeys::default());
    assert_eq!(fed(b"\x1b]11;rgb:0000/0000/0000\x07a"), a, "OSC to BEL");
    assert_eq!(fed(b"\x1bP1$r0 q\x1b\\a"), a, "DCS to ST");
    assert_eq!(fed(b"\x1b[?1;2ca"), a, "a device's attributes");
    assert_eq!(fed(b"\x1b[200~a"), a, "a paste's start");
}

/// U12b: the terminal's answers to the program's questions - sixel named among a VT220's (or later)
/// attributes, a cell's pixels; a terminal without sixel, an older one's numbers and other window
/// reports tell nothing.
#[test]
fn a_terminals_answers_of_sixel_and_its_cell() {
    let sixel = TerminalAnswers {
        sixel: true,
        cell: None,
    };
    assert_eq!(
        answered(b"\x1b[?63;1;2;4;6;9;15;16;22;28c"),
        sixel,
        "xterm as a VT340"
    );
    assert_eq!(answered(b"\x1b[?65;1;4;9c"), sixel, "VTE with sixel");
    let none = TerminalAnswers::default();
    assert_eq!(answered(b"\x1b[?65;1;9c"), none, "VTE without");
    assert_eq!(
        answered(b"\x1b[?1;4c"),
        none,
        "a VT100's option, no attribute"
    );
    let cell = TerminalAnswers {
        sixel: false,
        cell: Some((10, 20)),
    };
    assert_eq!(answered(b"\x1b[6;20;10t"), cell, "height then width");
    assert_eq!(answered(b"\x1b[6;0;10t"), none, "no cell");
    assert_eq!(answered(b"\x1b[4;600;800t"), none, "the window's pixels");
    let both = TerminalAnswers {
        sixel: true,
        cell: Some((10, 20)),
    };
    assert_eq!(
        answered(b"\x1b[?62;4c\x1b[6;20;10ta"),
        both,
        "kept together"
    );
}

/// What the terminal answered with `bytes`; an answer makes no record (the keys after it do).
fn answered(bytes: &[u8]) -> TerminalAnswers {
    let mut parser = parser();
    let records = parser.feed(bytes, Instant::now());
    let others = records
        .iter()
        .filter(|record| !matches!(record, ConsoleRecord::Key(_)))
        .count();
    assert_eq!(others, 0, "{records:?}");
    parser.answers()
}

#[test]
fn focus_reports() {
    assert_eq!(fed(b"\x1b[I"), vec![ConsoleRecord::Focus(true)]);
    assert_eq!(fed(b"\x1b[O"), vec![ConsoleRecord::Focus(false)]);
}

fn mouse(record: &ConsoleRecord) -> MouseRecord {
    match record {
        ConsoleRecord::Mouse(mouse) => *mouse,
        other => panic!("not the mouse: {other:?}"),
    }
}

#[test]
fn sgr_mouse_presses_releases_and_moves() {
    let mut parser = parser();
    let now = Instant::now();
    let records = parser.feed(
        b"\x1b[<0;10;5M\x1b[<32;11;5M\x1b[<0;11;5m\x1b[<35;12;6M",
        now,
    );
    let [pressed, dragged, released, moved] = records.as_slice() else {
        panic!("four records: {records:?}");
    };
    let left = MouseButtons {
        left: true,
        ..MouseButtons::default()
    };
    let pressed = mouse(pressed);
    assert_eq!((pressed.column, pressed.row), (9, 4), "counted from 0");
    assert_eq!((pressed.buttons, pressed.kind), (left, MouseKind::Button));
    let dragged = mouse(dragged);
    assert_eq!((dragged.buttons, dragged.kind), (left, MouseKind::Moved));
    let released = mouse(released);
    assert_eq!(
        (released.buttons, released.kind),
        (MouseButtons::default(), MouseKind::Button)
    );
    let moved = mouse(moved);
    assert_eq!((moved.column, moved.row), (11, 5));
    assert_eq!(
        (moved.buttons, moved.kind),
        (MouseButtons::default(), MouseKind::Moved)
    );
}

#[test]
fn a_second_press_soon_on_the_same_cell_is_a_double_click() {
    let mut parser = parser();
    let start = Instant::now();
    let click = b"\x1b[<0;3;3M\x1b[<0;3;3m";
    let first = parser.feed(click, start);
    assert_eq!(mouse(&first[0]).kind, MouseKind::Button);
    let second = parser.feed(click, start + DOUBLE / 2);
    assert_eq!(mouse(&second[0]).kind, MouseKind::DoubleClick);
    let third = parser.feed(click, start + DOUBLE * 3 / 4);
    assert_eq!(
        mouse(&third[0]).kind,
        MouseKind::Button,
        "a third starts again"
    );
    let late = parser.feed(click, start + DOUBLE * 3);
    assert_eq!(mouse(&late[0]).kind, MouseKind::Button, "too late");
    let elsewhere = parser.feed(b"\x1b[<0;4;3M", start + DOUBLE * 3);
    assert_eq!(mouse(&elsewhere[0]).kind, MouseKind::Button, "another cell");
    let right = parser.feed(b"\x1b[<2;4;3M", start + DOUBLE * 3);
    assert_eq!(mouse(&right[0]).kind, MouseKind::Button, "another button");
}

#[test]
fn the_wheel_and_the_modifiers_of_the_mouse() {
    let now = Instant::now();
    let records = parser().feed(b"\x1b[<64;1;1M\x1b[<65;1;1M\x1b[<67;1;1M\x1b[<20;1;1M", now);
    let kinds: Vec<MouseKind> = records.iter().map(|record| mouse(record).kind).collect();
    assert_eq!(
        kinds[..3],
        [
            MouseKind::Wheel(120),
            MouseKind::Wheel(-120),
            MouseKind::HorizontalWheel(120)
        ]
    );
    let control = mouse(&records[3]).control;
    assert!(control.shift && control.left_ctrl && !control.left_alt);
}

#[test]
fn x10_mouse_reports() {
    let now = Instant::now();
    let records = parser().feed(b"\x1b[M *%\x1b[M#*%", now);
    let pressed = mouse(&records[0]);
    assert_eq!((pressed.column, pressed.row), (9, 4));
    assert!(pressed.buttons.left);
    let released = mouse(&records[1]);
    assert_eq!(released.buttons, MouseButtons::default());
}

#[test]
fn win32_input_mode_records_are_taken_whole() {
    let records = fed(b"\x1b[65;30;1;1;8;1_\x1b[17;29;0;0;0;1_");
    let ctrl_a = KeyRecord {
        down: true,
        virtual_key: 0x41,
        unit: 1,
        control: ctrl(),
    };
    let ctrl_up = KeyRecord {
        down: false,
        virtual_key: 0x11,
        unit: 0,
        control: ControlKeys::default(),
    };
    assert_eq!(
        records,
        [ConsoleRecord::Key(ctrl_a), ConsoleRecord::Key(ctrl_up)]
    );
    let right = fed(b"\x1b[49;2;49;1;4_");
    let ConsoleRecord::Key(right) = right[0] else {
        panic!("a key");
    };
    assert!(
        right.control.right_ctrl && !right.control.left_ctrl,
        "the right Ctrl"
    );
    let all = fed(b"\x1b[16;;;;31_");
    let ConsoleRecord::Key(all) = all[0] else {
        panic!("a key");
    };
    let state = all.control;
    assert!(
        state.shift && state.left_ctrl && state.right_ctrl && state.left_alt && state.right_alt
    );
}

/// win32-input-mode's records with no key carrying `text` one character each, down and up.
fn carried(text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    for unit in text.encode_utf16() {
        bytes.extend(format!("\x1b[0;0;{unit};1;0;1_\x1b[0;0;{unit};0;0;1_").bytes());
    }
    bytes
}

#[test]
fn sequences_carried_in_win32_records_are_read_on_their_own() {
    let records = fed(&carried("\x1b[<0;5;3M"));
    let [pressed] = records.as_slice() else {
        panic!("one record: {records:?}");
    };
    let pressed = mouse(pressed);
    assert_eq!((pressed.column, pressed.row), (4, 2));
    assert!(pressed.buttons.left);
    let pasted = fed(&carried("ж😀"));
    let mut units = [0_u16; 2];
    let pair = '😀'.encode_utf16(&mut units);
    let plain = ControlKeys::default();
    let expected = vec![
        record(true, 0, unit('ж'), plain),
        record(false, 0, unit('ж'), plain),
        record(true, 0, pair[0], plain),
        record(true, 0, pair[1], plain),
        record(false, 0, pair[1], plain),
    ];
    assert_eq!(pasted, expected);
}

#[test]
fn a_plain_terminals_modifiers_are_let_go_after_a_while() {
    let mut parser = parser();
    let start = Instant::now();
    parser.feed(b"\x1b[1;2B", start);
    assert_eq!(parser.deadline(), Some(start + HELD_FOR));
    assert!(parser.tick(start + HELD_FOR / 2).is_empty());
    let let_go = parser.tick(start + HELD_FOR);
    assert_eq!(let_go, vec![record(false, 0, 0, ControlKeys::default())]);
    assert_eq!(parser.deadline(), None);
    parser.feed(b"\x1b[1;2B", start);
    parser.feed(b"a", start);
    assert_eq!(
        parser.deadline(),
        None,
        "a key without them lets them go at once"
    );
}

#[test]
fn win32_input_mode_tells_the_modifiers_itself() {
    let mut parser = parser();
    let start = Instant::now();
    parser.feed(b"\x1b[16;42;0;1;16;1_", start);
    parser.feed(b"\x1b[1;2B", start);
    assert_eq!(parser.deadline(), None, "no letting go after win32 records");
}
