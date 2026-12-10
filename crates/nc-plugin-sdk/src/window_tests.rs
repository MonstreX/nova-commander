//! A plugin's window through the SDK (ADR-0038): the frame's cells and colours, the handler's events and
//! answers on a host that plays a short session, the program's viewer and editor asked.

use std::cell::RefCell;

use super::*;
use crate::api::{NcHost, NcStr};

pub(crate) unsafe extern "C" fn no_window(_context: *mut c_void, _window: *const NcWindow) -> i32 {
    1
}

pub(crate) unsafe extern "C" fn no_colors(
    _context: *mut c_void,
    _roles: *const NcColorRole,
    _count: usize,
) -> i32 {
    0
}

pub(crate) unsafe extern "C" fn no_open_file(
    _context: *mut c_void,
    _path: NcStr,
    _title: NcStr,
    _how: u32,
    _code_page: u32,
    _answer: *mut u32,
) -> i32 {
    1
}

#[test]
fn a_frame_puts_cells_in_their_colours() {
    let mut cells = vec![NcCell::BLANK; 6];
    let mut frame = Frame::new(3, 2, &mut cells);
    let mut style = Style::new(Color::Rgb(1, 2, 3), Color::Index(9));
    style.bold = true;
    frame.put(1, 1, 'x', style);
    frame.put(3, 0, 'y', style);
    frame.put(0, 0, 'r', Style::role(4));
    assert_eq!(cells[4].ch, u32::from('x'));
    assert_eq!(cells[4].fg, api::COLOR_RGB | 0x01_0203);
    assert_eq!(cells[4].bg, api::COLOR_INDEX | 9);
    assert_eq!(cells[4].attrs, api::CELL_BOLD);
    assert_eq!(cells[0].fg, api::COLOR_ROLE | 4);
    assert!(
        cells.iter().all(|cell| cell.ch != u32::from('y')),
        "outside"
    );
}

#[test]
fn text_stops_at_the_edge_and_a_wide_character_takes_two_cells() {
    let mut cells = vec![NcCell::BLANK; 4];
    let mut frame = Frame::new(4, 1, &mut cells);
    let after = frame.text(0, 0, "a漢bc", Style::default());
    assert_eq!(after, 4);
    let text: String = cells
        .iter()
        .filter_map(|cell| char::from_u32(cell.ch))
        .collect();
    assert_eq!(text, "a漢 b");
}

/// What the faked host's window heard.
#[derive(Default)]
struct Session {
    heard: RefCell<Vec<String>>,
}

/// The host's window: init, a draw of 2x1, the key "Esc", then a close told.
unsafe extern "C" fn playing(context: *mut c_void, window: *const NcWindow) -> i32 {
    // SAFETY: the test's session and the SDK's window, alive through the call.
    let (session, window) = unsafe { (&*context.cast::<Session>(), &*window) };
    let mut cells = [NcCell::BLANK; 2];
    let ask = |kind: u32, key: &str, cells: *mut NcCell| {
        let event = NcWindowEvent {
            kind,
            width: 2,
            height: 1,
            cells,
            key: NcStr::new(key),
            ..NcWindowEvent::of(kind)
        };
        let mut answer = NcWindowAnswer::EMPTY;
        // SAFETY: the window's own handler with its state, on this thread.
        let failed = unsafe { (window.handler)(window.handler_state, &event, &mut answer) };
        // SAFETY: the title the SDK keeps until its next call.
        let title = unsafe { answer.title.as_str() }.to_string();
        session.heard.borrow_mut().push(format!(
            "{kind}: {failed} flags {} tick {} title {title}",
            answer.flags, answer.tick
        ));
        answer.flags
    };
    let _ = ask(api::WINDOW_INIT, "", std::ptr::null_mut());
    let _ = ask(api::WINDOW_DRAW, "", cells.as_mut_ptr());
    let flags = ask(api::WINDOW_KEY, "Esc", std::ptr::null_mut());
    if flags & api::ANSWER_CLOSE != 0 {
        let _ = ask(api::WINDOW_CLOSE, "", std::ptr::null_mut());
    }
    let drawn: String = cells
        .iter()
        .filter_map(|cell| char::from_u32(cell.ch))
        .collect();
    session.heard.borrow_mut().push(format!("drawn {drawn}"));
    0
}

struct Plain {
    closed: bool,
}

impl Window for Plain {
    fn init(&mut self, _host: &Host, width: u16, _height: u16) -> Reply {
        Reply::draw().tick(u32::from(width) * 100).title("Plain")
    }

    fn draw(&mut self, _host: &Host, frame: &mut Frame<'_>) {
        frame.text(0, 0, "ok", Style::default());
    }

    fn key(&mut self, _host: &Host, key: &str, _ch: Option<char>) -> Reply {
        if key == "Esc" {
            Reply::close()
        } else {
            Reply::pass()
        }
    }

    fn closed(&mut self, _host: &Host) {
        self.closed = true;
    }
}

#[test]
fn a_window_answers_the_hosts_events() {
    let session = Session::default();
    let table = NcHost {
        context: (&raw const session).cast_mut().cast(),
        window: playing,
        ..crate::tests::host(api::API_VERSION)
    };
    let host = Host {
        table: &raw const table,
    };
    let mut plain = Plain { closed: false };
    assert!(host.open_window("Plain", None, &mut plain).is_ok());
    assert!(plain.closed);
    let draw_title = api::ANSWER_DRAW | api::ANSWER_TITLE;
    assert_eq!(
        *session.heard.borrow(),
        [
            format!("0: 0 flags {draw_title} tick 200 title Plain"),
            "1: 0 flags 0 tick 0 title ".to_string(),
            format!("2: 0 flags {} tick 0 title ", api::ANSWER_CLOSE),
            "6: 0 flags 0 tick 0 title ".to_string(),
            "drawn ok".to_string(),
        ]
    );
}

#[test]
fn a_window_the_host_cannot_show_fails() {
    let table = crate::tests::host(api::API_VERSION);
    let host = Host {
        table: &raw const table,
    };
    let mut plain = Plain { closed: false };
    assert!(host.open_window("Plain", None, &mut plain).is_err());
    assert_eq!(
        host.edit_file(std::path::Path::new("a.dbf"), None, None),
        None
    );
}

/// The host's window drawn once with graphics (cells of 10 x 20, sixel found); what the picture said.
unsafe extern "C" fn painting(context: *mut c_void, window: *const NcWindow) -> i32 {
    // SAFETY: the test's session and the SDK's window, alive through the call.
    let (session, window) = unsafe { (&*context.cast::<Session>(), &*window) };
    let mut cells = [NcCell::BLANK; 2];
    let mut picture = api::NcPicture::EMPTY;
    let event = NcWindowEvent {
        width: 2,
        height: 1,
        cells: cells.as_mut_ptr(),
        cell_width: 10,
        cell_height: 20,
        graphics: api::GRAPHICS_SIXEL,
        picture: &raw mut picture,
        ..NcWindowEvent::of(api::WINDOW_DRAW)
    };
    let mut answer = NcWindowAnswer::EMPTY;
    // SAFETY: the window's own handler with its state, on this thread.
    let _ = unsafe { (window.handler)(window.handler_state, &event, &mut answer) };
    // SAFETY: the SDK keeps the pixels until its next call.
    let pixels = unsafe { std::slice::from_raw_parts(picture.pixels, picture.len) };
    session.heard.borrow_mut().push(format!(
        "{} {} {}x{} {}x{} key {} protocol {} first {}",
        picture.x,
        picture.y,
        picture.cols,
        picture.rows,
        picture.width,
        picture.height,
        picture.key,
        picture.protocol,
        pixels[0]
    ));
    0
}

/// A window putting a picture of 2 x 1 pixels over its second cell when it may.
struct Painter {
    found: Option<Graphics>,
}

impl Window for Painter {
    fn draw(&mut self, _host: &Host, frame: &mut Frame<'_>) {
        self.found = frame.graphics;
        frame.picture(Picture {
            at: (1, 0),
            cells: (1, 1),
            size: (2, 1),
            pixels: vec![7; 3],
            key: 1,
            protocol: None,
        });
        assert!(
            frame.picture.is_none(),
            "pixels of another size are left out"
        );
        frame.picture(Picture {
            at: (1, 0),
            cells: (1, 1),
            size: (2, 1),
            pixels: vec![9; 8],
            key: 5,
            protocol: Some(Protocol::Kitty),
        });
    }

    fn key(&mut self, _host: &Host, _key: &str, _ch: Option<char>) -> Reply {
        Reply::default()
    }
}

#[test]
fn a_picture_goes_to_the_host_with_its_pixels() {
    let session = Session::default();
    let table = NcHost {
        context: (&raw const session).cast_mut().cast(),
        window: painting,
        ..crate::tests::host(api::API_VERSION)
    };
    let host = Host {
        table: &raw const table,
    };
    let mut painter = Painter { found: None };
    assert!(host.open_window("Painter", None, &mut painter).is_ok());
    assert_eq!(
        painter.found,
        Some(Graphics {
            cell: (10, 20),
            found: Some(Protocol::Sixel),
            screen: None,
        })
    );
    assert_eq!(
        *session.heard.borrow(),
        [format!(
            "1 0 1x1 2x1 key 5 protocol {} first 9",
            api::GRAPHICS_KITTY
        )]
    );
}

#[test]
fn a_frame_without_graphics_takes_no_picture() {
    let mut cells = [NcCell::BLANK; 1];
    let mut frame = Frame::new(1, 1, &mut cells);
    frame.picture(Picture {
        at: (0, 0),
        cells: (1, 1),
        size: (1, 1),
        pixels: vec![0; 4],
        key: 1,
        protocol: Some(Protocol::Sixel),
    });
    assert!(frame.picture.is_none());
}

/// API 19: the window over the classic console is a protocol of its own, both ways; an unknown one
/// none.
#[test]
fn the_console_window_is_a_protocol() {
    assert_eq!(Protocol::of(api::GRAPHICS_WINDOW), Some(Protocol::Window));
    assert_eq!(Protocol::code(Some(Protocol::Window)), api::GRAPHICS_WINDOW);
    assert_eq!(Protocol::code(Some(Protocol::Kitty)), api::GRAPHICS_KITTY);
    assert_eq!(Protocol::code(None), api::GRAPHICS_NONE);
    assert_eq!(Protocol::of(api::GRAPHICS_WINDOW + 1), None);
}
