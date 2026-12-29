use std::collections::HashMap;
use std::sync::Arc;

use super::*;
use crate::plugin_host::plugin_window::Pixels;

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    move |name| map.get(name).cloned()
}

/// What the environment alone tells (the system telling nothing of the window).
fn detect_env(var: &dyn Fn(&str) -> Option<String>, cell: Option<(u16, u16)>) -> Graphics {
    detect(var, cell, None, None)
}

#[test]
fn windows_terminal_draws_sixel_in_its_virtual_cells() {
    let found = detect_env(&env(&[("WT_SESSION", "x")]), Some((8, 16)));
    assert_eq!(
        found,
        Graphics {
            cell: (10, 20),
            found: GRAPHICS_SIXEL
        }
    );
}

/// Review I9: a console the system says is not Windows Terminal's draws no pixels though it inherited
/// `WT_SESSION` (the classic console started from a terminal's tab).
#[test]
fn an_inherited_wt_session_in_another_console_draws_cells() {
    let wt = env(&[("WT_SESSION", "x")]);
    assert_eq!(detect(&wt, None, Some(false), None).found, GRAPHICS_NONE);
    assert_eq!(detect(&wt, None, Some(true), None).found, GRAPHICS_SIXEL);
    assert_eq!(detect(&wt, None, None, None).found, GRAPHICS_SIXEL);
    let none = env(&[]);
    assert_eq!(
        detect(&none, None, Some(true), None).found,
        GRAPHICS_SIXEL,
        "a new console after a detach"
    );
    let kitty = env(&[("KITTY_WINDOW_ID", "1")]);
    assert_eq!(
        detect(&kitty, None, Some(false), None).found,
        GRAPHICS_KITTY
    );
}

#[test]
fn kitty_and_its_kin_are_told_by_their_names() {
    let cell = Some((9, 18));
    assert_eq!(
        detect_env(&env(&[("KITTY_WINDOW_ID", "1")]), cell).found,
        GRAPHICS_KITTY
    );
    assert_eq!(
        detect_env(&env(&[("TERM_PROGRAM", "WezTerm")]), cell).found,
        GRAPHICS_KITTY
    );
    assert_eq!(
        detect_env(&env(&[("TERM", "xterm-ghostty")]), cell).found,
        GRAPHICS_KITTY
    );
    assert_eq!(
        detect_env(&env(&[("TERM", "foot")]), cell).found,
        GRAPHICS_SIXEL
    );
    assert_eq!(
        detect_env(&env(&[("KITTY_WINDOW_ID", "1")]), cell).cell,
        (9, 18)
    );
}

#[test]
fn an_unknown_terminal_draws_cells_with_a_cell_taken() {
    let found = detect_env(&env(&[("TERM", "xterm-256color")]), None);
    assert_eq!(
        found,
        Graphics {
            cell: (10, 20),
            found: GRAPHICS_NONE
        }
    );
    assert_eq!(detect_env(&env(&[]), Some((0, 16))).cell, (10, 20));
}

#[test]
fn colours_become_rgb() {
    assert_eq!(rgb_of(Color::Rgb(1, 2, 3)), [1, 2, 3]);
    assert_eq!(rgb_of(Color::Black), [0, 0, 0]);
    assert_eq!(rgb_of(Color::Blue), [0, 0, 128]);
    assert_eq!(rgb_of(Color::White), [255, 255, 255]);
    assert_eq!(rgb_of(Color::Indexed(14)), [255, 255, 0]);
    assert_eq!(rgb_of(Color::Reset), [0, 0, 0]);
}

fn wanted(key: u64, at: (u16, u16), protocol: u32) -> Wanted {
    Wanted {
        picture: Picture {
            at,
            cells: (2, 1),
            size: (2, 2),
            pixels: Pixels(Arc::from(vec![255; 16])),
            key,
            protocol,
        },
        place: Place {
            key,
            at,
            cells: (2, 1),
            protocol,
            screen: (10, 5),
            backdrop: [0, 0, 0],
        },
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn a_picture_is_sent_once_at_its_place() {
    let mut painter = Painter::default();
    let mut out = Vec::new();
    let shown = wanted(1, (3, 1), GRAPHICS_KITTY);
    assert!(!painter.paint(Some(&shown), &mut out).unwrap());
    let sent = text(&out);
    assert!(sent.starts_with("\x1b7\x1b[2;4H\x1b_Ga=T"), "{sent:?}");
    assert!(sent.ends_with("\x1b\\\x1b8"), "{sent:?}");
    out.clear();
    assert!(!painter.paint(Some(&shown), &mut out).unwrap());
    assert!(out.is_empty(), "the same picture is not sent again");
}

#[test]
fn a_kitty_picture_going_away_is_deleted() {
    let mut painter = Painter::default();
    let mut out = Vec::new();
    let _ = painter.paint(Some(&wanted(1, (0, 0), GRAPHICS_KITTY)), &mut out);
    out.clear();
    assert!(!painter.paint(None, &mut out).unwrap());
    assert_eq!(text(&out), "\x1b_Ga=d,d=I,i=1,q=2\x1b\\");
    out.clear();
    let _ = painter.paint(Some(&wanted(2, (0, 0), GRAPHICS_KITTY)), &mut out);
    assert!(text(&out).contains("a=T"), "shown again");
}

#[test]
fn a_sixel_picture_going_away_or_moving_wants_the_screen_drawn_again() {
    let mut painter = Painter::default();
    let mut out = Vec::new();
    let _ = painter.paint(Some(&wanted(1, (0, 0), GRAPHICS_SIXEL)), &mut out);
    assert!(text(&out).contains("\x1bP0;1;0q"));
    out.clear();
    // The next frame of an animation in the same place: drawn over the last once it is encoded.
    let next = wanted(2, (0, 0), GRAPHICS_SIXEL);
    assert!(!painter.paint(Some(&next), &mut out).unwrap());
    wait_ready(&mut painter);
    assert!(!painter.paint(Some(&next), &mut out).unwrap());
    assert!(text(&out).contains("\x1bP0;1;0q"));
    out.clear();
    let moved = wanted(2, (1, 0), GRAPHICS_SIXEL);
    assert!(painter.paint(Some(&moved), &mut out).unwrap());
    assert!(out.is_empty());
    assert!(!painter.paint(Some(&moved), &mut out).unwrap());
    assert!(text(&out).starts_with("\x1b7\x1b[1;2H\x1bP"));
    out.clear();
    assert!(painter.paint(None, &mut out).unwrap());
    assert!(!painter.paint(None, &mut out).unwrap());
}

/// The painter's encoding aside waited for (a second at most).
fn wait_ready(painter: &mut Painter) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(1);
    while !painter.ready() {
        assert!(std::time::Instant::now() < until, "never encoded");
        std::thread::yield_now();
    }
}

/// Review M11: an animation's next frame is encoded off the UI thread, the one shown staying; a frame
/// encoded meanwhile is shown though a later one is wanted (the frames at the encoder's pace).
#[test]
fn an_animations_frames_are_encoded_aside() {
    let mut painter = Painter::default();
    let mut out = Vec::new();
    let _ = painter.paint(Some(&wanted(1, (0, 0), GRAPHICS_KITTY)), &mut out);
    out.clear();
    assert!(
        !painter
            .paint(Some(&wanted(2, (0, 0), GRAPHICS_KITTY)), &mut out)
            .unwrap()
    );
    assert!(
        out.is_empty(),
        "the first frame stays while the second is encoded"
    );
    assert!(
        !painter
            .paint(Some(&wanted(3, (0, 0), GRAPHICS_KITTY)), &mut out)
            .unwrap()
    );
    assert!(out.is_empty(), "one encoding at a time");
    wait_ready(&mut painter);
    assert!(
        !painter
            .paint(Some(&wanted(3, (0, 0), GRAPHICS_KITTY)), &mut out)
            .unwrap()
    );
    assert!(text(&out).contains("a=T"), "the second shown meanwhile");
    out.clear();
    wait_ready(&mut painter);
    assert!(
        !painter
            .paint(Some(&wanted(3, (0, 0), GRAPHICS_KITTY)), &mut out)
            .unwrap()
    );
    assert!(text(&out).contains("a=T"), "then the third");
    out.clear();
    assert!(
        !painter
            .paint(Some(&wanted(3, (0, 0), GRAPHICS_KITTY)), &mut out)
            .unwrap()
    );
    assert!(out.is_empty(), "shown already");
    assert!(!painter.ready(), "nothing more encoded");
}

#[test]
fn a_resized_screen_takes_the_picture_again() {
    let mut painter = Painter::default();
    let mut out = Vec::new();
    let shown = wanted(1, (0, 0), GRAPHICS_KITTY);
    let _ = painter.paint(Some(&shown), &mut out);
    out.clear();
    let mut resized = shown.clone();
    resized.place.screen = (20, 5);
    assert!(!painter.paint(Some(&resized), &mut out).unwrap());
    assert!(
        text(&out).starts_with("\x1b_Ga=d"),
        "the old one deleted first"
    );
    assert!(text(&out).contains("a=T"));
}

#[test]
fn a_sixel_picture_on_the_last_row_leaves_it_out() {
    let mut place = wanted(1, (0, 3), GRAPHICS_SIXEL).place;
    place.cells = (2, 2);
    // 20 rows kept, ended at the last whole band of six (the review's note: 18..23 reached row 1).
    assert_eq!(sixel_rows(&place, 40), 18);
    assert_eq!(sixel_rows(&place, u32::MAX), 2_147_483_646, "no overflow");
    place.at.1 = 2;
    assert_eq!(sixel_rows(&place, 40), 40);
    place.at.1 = u16::MAX;
    place.screen.1 = u16::MAX;
    assert_eq!(
        sixel_rows(&place, 40),
        18,
        "the place's sum not overflowing"
    );
}

/// A picture of one cell row on the screen's last row shows no rows at all; one of no rows past the
/// screen divides by nothing.
#[test]
fn a_one_row_picture_on_the_last_row_shows_nothing() {
    let mut place = wanted(1, (0, 4), GRAPHICS_SIXEL).place;
    assert_eq!(place.cells, (2, 1));
    assert_eq!(sixel_rows(&place, 20), 0);
    place.at.1 = 3;
    assert_eq!(sixel_rows(&place, 20), 20, "the row above the last: whole");
    place.cells = (2, 0);
    place.at.1 = 5;
    assert_eq!(sixel_rows(&place, 20), 0, "no rows: none, no panic");
    let mut tall = wanted(1, (0, 0), GRAPHICS_SIXEL).place;
    tall.cells = (2, 5);
    assert_eq!(sixel_rows(&tall, 100), 78, "4/5 of 100 is 80, cut to 78");
    tall.cells = (2, 4);
    assert_eq!(sixel_rows(&tall, 100), 100, "ends a row above the last");
}

/// Kitty's kin by every name, sixel's by theirs; an empty variable is no terminal's.
#[test]
fn every_terminal_name_is_told() {
    let found = |name: &str, value: &str| detect_env(&env(&[(name, value)]), None).found;
    assert_eq!(
        found("GHOSTTY_RESOURCES_DIR", "/usr/share/ghostty"),
        GRAPHICS_KITTY
    );
    assert_eq!(found("TERM", "xterm-kitty"), GRAPHICS_KITTY);
    assert_eq!(found("TERM", "XTERM-KITTY"), GRAPHICS_KITTY, "any case");
    assert_eq!(found("TERM_PROGRAM", "ghostty"), GRAPHICS_KITTY);
    assert_eq!(found("TERM", "foot-extra"), GRAPHICS_SIXEL);
    assert_eq!(found("TERM", "mlterm"), GRAPHICS_SIXEL);
    assert_eq!(found("TERM_PROGRAM", "mintty"), GRAPHICS_SIXEL);
    assert_eq!(found("TERM_PROGRAM", "MinTTY"), GRAPHICS_SIXEL, "any case");
    let empty = env(&[("KITTY_WINDOW_ID", ""), ("WT_SESSION", "")]);
    assert_eq!(detect_env(&empty, None).found, GRAPHICS_NONE);
    let other = env(&[("TERM_PROGRAM", "vscode"), ("TERM", "xterm")]);
    assert_eq!(detect_env(&other, None).found, GRAPHICS_NONE);
}

/// The cell the terminal reports is taken unless Windows Terminal draws (its virtual cell), and then
/// still when kitty's protocol is the one; a cell of no width or no height is none.
#[test]
fn the_reported_cell_is_taken_unless_windows_terminal_draws() {
    let both = env(&[("WT_SESSION", "x"), ("KITTY_WINDOW_ID", "1")]);
    assert_eq!(
        detect_env(&both, Some((9, 18))),
        Graphics {
            cell: (9, 18),
            found: GRAPHICS_KITTY
        }
    );
    let wt = env(&[("WT_SESSION", "x")]);
    assert_eq!(
        detect(&wt, Some((8, 16)), Some(false), None),
        Graphics {
            cell: (8, 16),
            found: GRAPHICS_NONE
        },
        "not Windows Terminal's window: the cell reported"
    );
    assert_eq!(detect(&wt, Some((8, 16)), Some(true), None).cell, (10, 20));
    let foot = env(&[("TERM", "foot")]);
    assert_eq!(detect_env(&foot, Some((7, 15))).cell, (7, 15));
    assert_eq!(detect_env(&foot, Some((16, 0))).cell, (10, 20), "no height");
    assert_eq!(detect_env(&foot, Some((0, 0))).cell, (10, 20));
}

/// The same picture over another colour is encoded anew aside, the one shown staying meanwhile.
#[test]
fn a_changed_backdrop_is_encoded_anew() {
    let mut painter = Painter::default();
    let mut out = Vec::new();
    let first = wanted(1, (0, 0), GRAPHICS_SIXEL);
    let _ = painter.paint(Some(&first), &mut out);
    out.clear();
    let mut over_blue = first.clone();
    over_blue.place.backdrop = [0, 0, 128];
    assert!(!painter.paint(Some(&over_blue), &mut out).unwrap());
    assert!(out.is_empty(), "the old one stays while the new is encoded");
    wait_ready(&mut painter);
    assert!(!painter.paint(Some(&over_blue), &mut out).unwrap());
    assert!(text(&out).starts_with("\x1b7\x1b[1;1H\x1bP"), "shown anew");
    out.clear();
    assert!(!painter.paint(Some(&over_blue), &mut out).unwrap());
    assert!(out.is_empty());
}

/// The cursor is put at the picture's cell counted from one, and given back after it.
#[test]
fn a_picture_is_written_at_its_cell_counted_from_one() {
    let mut painter = Painter::default();
    let mut out = Vec::new();
    let _ = painter.paint(Some(&wanted(1, (7, 3), GRAPHICS_SIXEL)), &mut out);
    let sent = text(&out);
    assert!(sent.starts_with("\x1b7\x1b[4;8H\x1bP"), "{sent:?}");
    assert!(sent.ends_with("\x1b8"), "{sent:?}");
}

/// U7c: in the classic console (its font cell known) a window of the program's own draws the pixels,
/// of the console's cell; a terminal the environment names keeps its own protocol; no cell, none.
#[test]
fn the_classic_console_draws_by_a_window_of_its_own() {
    let plain = env(&[]);
    assert_eq!(
        detect(&plain, None, Some(false), Some((12, 24))),
        Graphics {
            cell: (12, 24),
            found: GRAPHICS_WINDOW
        }
    );
    assert_eq!(
        detect(&plain, None, None, Some((0, 24))).found,
        GRAPHICS_NONE
    );
    assert_eq!(detect(&plain, None, None, None).found, GRAPHICS_NONE);
    let wt = env(&[("WT_SESSION", "x")]);
    assert_eq!(
        detect(&wt, None, Some(true), Some((12, 24))).found,
        GRAPHICS_SIXEL
    );
    let kitty = env(&[("KITTY_WINDOW_ID", "1")]);
    assert_eq!(
        detect(&kitty, None, None, Some((12, 24))).found,
        GRAPHICS_KITTY
    );
}

/// U7c: a picture's pixels laid over the cell's colour by their alpha, as blue, green, red.
#[test]
fn the_console_windows_pixels_are_laid_over_the_backdrop() {
    let rgba = [10, 20, 30, 255, 10, 20, 30, 0, 200, 100, 0, 128];
    assert_eq!(
        bgra_over(&rgba, [0, 0, 255]),
        [30, 20, 10, 0, 255, 0, 0, 0, 127, 50, 100, 0]
    );
    assert!(
        bgra_over(&[1, 2, 3], [0, 0, 0]).is_empty(),
        "no whole pixel"
    );
}

/// U7c: the console's window shows a picture once, again when it changes, and takes it away when none
/// is wanted; the screen's cells are never written nor drawn anew.
#[test]
fn the_console_window_shows_and_takes_away_its_picture() {
    let mut painter = Painter::default();
    let mut out = Vec::new();
    let before = console_pictures().len();
    let shown = wanted(1, (3, 1), GRAPHICS_WINDOW);
    assert!(!painter.paint(Some(&shown), &mut out).unwrap());
    assert!(!painter.paint(Some(&shown), &mut out).unwrap());
    assert_eq!(console_pictures()[before..], [Some((3, 1))], "shown once");
    assert!(
        !painter
            .paint(Some(&wanted(2, (3, 1), GRAPHICS_WINDOW)), &mut out)
            .unwrap()
    );
    assert!(
        !painter
            .paint(Some(&wanted(2, (0, 2), GRAPHICS_WINDOW)), &mut out)
            .unwrap()
    );
    assert!(!painter.paint(None, &mut out).unwrap(), "no redraw");
    assert!(!painter.paint(None, &mut out).unwrap());
    assert_eq!(
        console_pictures()[before..],
        [Some((3, 1)), Some((3, 1)), Some((0, 2)), None],
        "an animation's frame, a move, then away once"
    );
    assert!(out.is_empty(), "no escapes: {out:?}");
}

/// U10d: the picture over the whole monitor goes in the program's own window too: the console's one
/// taken away first, then it shown; a sixel picture after it takes it away and writes its escapes.
#[test]
fn the_monitors_picture_takes_the_place_of_the_console_windows() {
    let mut painter = Painter::default();
    let mut out = Vec::new();
    let before = console_pictures().len();
    painter
        .paint(Some(&wanted(1, (3, 1), GRAPHICS_WINDOW)), &mut out)
        .unwrap();
    painter
        .paint(Some(&wanted(2, (0, 0), GRAPHICS_SCREEN)), &mut out)
        .unwrap();
    painter
        .paint(Some(&wanted(2, (0, 0), GRAPHICS_SCREEN)), &mut out)
        .unwrap();
    assert_eq!(
        console_pictures()[before..],
        [Some((3, 1)), None, Some((0, 0))],
        "the console's away, the monitor's shown once"
    );
    assert!(out.is_empty(), "no escapes: {out:?}");
    painter
        .paint(Some(&wanted(3, (1, 1), GRAPHICS_SIXEL)), &mut out)
        .unwrap();
    assert_eq!(console_pictures()[before..].last(), Some(&None));
    assert!(!out.is_empty(), "the sixel picture written");
}

#[test]
fn the_quick_views_picture_goes_by_its_own_protocol_else_by_the_one_found() {
    use crate::app::Showing;
    let buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 100, 30));
    let (_temp, mut own) = quick_view_app((48, 16));
    let picture = |app: &mut crate::app::App| {
        let shown = app.quick_view.as_mut().unwrap().shown.as_mut().unwrap();
        let Showing::Plugin { shown, .. } = &mut shown.what else {
            panic!("no plugin's");
        };
        shown.picture.as_mut().unwrap().protocol = GRAPHICS_SIXEL;
    };
    picture(&mut own);
    let wanted = super::wanted(&own, &buffer).unwrap();
    assert_eq!(wanted.place.protocol, GRAPHICS_SIXEL, "the plugin's own");

    let (_temp, mut none) = quick_view_app((48, 16));
    none.plugin_windows.graphics.found = GRAPHICS_NONE;
    assert!(
        super::wanted(&none, &buffer).is_none(),
        "no protocol at all: the cells only"
    );
    picture(&mut none);
    assert!(
        super::wanted(&none, &buffer).is_some(),
        "the plugin named one"
    );
}

/// The panels with a quick view on the right whose plugin drew a frame of `frame` cells and a picture
/// at its cell (1, 2); the right panel's area at (50, 1), 50 x 20.
fn quick_view_app(frame: (u16, u16)) -> (tempfile::TempDir, crate::app::App) {
    use crate::app::{PanelArea, PluginShown, QuickView, Showing, Shown, Side};
    use crate::plugin_host::plugin_window::{Cell, Frame};
    let temp = tempfile::tempdir().unwrap();
    let mut app = crate::app::App::new(temp.path(), 100, 30, &crate::settings::Settings::default());
    app.plugin_windows.graphics = Graphics {
        cell: (10, 20),
        found: GRAPHICS_KITTY,
    };
    let mut shown = PluginShown::new(temp.path().join("a.png"), vec![0]);
    shown.frame = Some(Frame {
        width: frame.0,
        height: frame.1,
        cells: vec![Cell::BLANK; usize::from(frame.0) * usize::from(frame.1)],
    });
    shown.picture = Some(Picture {
        at: (1, 2),
        cells: (2, 1),
        size: (20, 20),
        pixels: Pixels(Arc::from(vec![255; 1600])),
        key: 7,
        protocol: GRAPHICS_NONE,
    });
    let what = Showing::Plugin {
        type_name: None,
        shown: Box::new(shown),
    };
    let path = crate::vfs::VfsPath::local(temp.path().join("a.png"));
    app.quick_view = Some(QuickView::showing(Side::Right, Some(Shown { path, what })));
    app.mouse.areas[Side::Right.index()] = Some(PanelArea {
        x: 50,
        y: 1,
        width: 50,
        height: 20,
        list: None,
    });
    (temp, app)
}

#[test]
fn the_quick_views_picture_lies_in_its_inner_area() {
    let buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, 100, 30));
    let (_temp, app) = quick_view_app((48, 16));
    let shown = super::wanted(&app, &buffer).unwrap();
    assert_eq!(
        shown.place.at,
        (52, 4),
        "inside the frame: (50 + 1 + 1, 1 + 1 + 2)"
    );
    assert_eq!(shown.place.protocol, GRAPHICS_KITTY, "the one found");
    assert_eq!(shown.place.key, 7);

    let (_temp, resized) = quick_view_app((40, 16));
    assert!(
        super::wanted(&resized, &buffer).is_none(),
        "drawn for another size"
    );

    let (_temp, mut covered) = quick_view_app((48, 16));
    covered.show_dialog(crate::app::Dialog::message("t", vec!["x".to_string()]));
    assert!(
        super::wanted(&covered, &buffer).is_none(),
        "a dialog over it"
    );

    let (_temp, shorter) = quick_view_app((48, 15));
    assert!(
        super::wanted(&shorter, &buffer).is_none(),
        "drawn for another height"
    );

    let (_temp, mut hidden) = quick_view_app((48, 16));
    hidden.mouse.areas[crate::app::Side::Right.index()] = None;
    assert!(
        super::wanted(&hidden, &buffer).is_none(),
        "the panel not drawn"
    );
}
