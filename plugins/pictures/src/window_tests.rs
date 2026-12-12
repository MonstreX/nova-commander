use image::{Rgba, RgbaImage};

use super::*;

fn window(width: u32, height: u32) -> (tempfile::TempDir, PictureWindow) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    RgbaImage::from_pixel(width, height, Rgba([200, 10, 10, 255]))
        .save(&path)
        .unwrap();
    let mut window = PictureWindow::new(&path);
    window.full = true;
    window.resized(40, 10);
    window.state.wait();
    (dir, window)
}

#[test]
fn the_title_tells_the_picture() {
    let (_dir, window) = window(160, 40);
    let millis = window.state.picture().unwrap().millis;
    assert_eq!(
        window.title(),
        format!(
            "a.png [160\u{d7}40]   25%   (image:PNG:cells)  {millis}+0+0+0={millis}ms - Pictures"
        )
    );
}

#[test]
fn the_title_line_takes_a_row_but_in_full_screen() {
    let (_dir, mut window) = window(160, 40);
    assert_eq!(window.view.area, (40, 20));
    assert!(window.apply(Act::FullScreen).draw);
    assert!(!window.full);
    assert_eq!(window.view.area, (40, 18));
    let mut buffer = vec![nc_plugin_sdk::api::NcCell::BLANK; 40 * 10];
    let mut cells = Cells::new(40, 10, &mut buffer);
    window.draw_cells(&mut cells);
    assert_eq!(buffer[0].ch, u32::from('a'));
    // Fitted 40 x 10 pixels in 40 x 18: two rows of the background above it, its cells all red.
    assert_eq!(buffer[40].bg, buffer[40 * 2].bg);
    assert_ne!(buffer[40 * 3].bg, buffer[40].bg);
    assert_eq!(buffer[40 * 3].bg, buffer[40 * 7].bg);
    window.config.title = "\\Z%".to_string();
    assert_eq!(window.title(), "25%");
}

#[test]
fn the_arrows_scroll_a_picture_larger_than_the_screen() {
    let (_dir, mut window) = window(160, 40);
    assert_eq!(window.view.area, (40, 20));
    assert!(!window.apply(Act::Scroll(1, 0)).draw);
    assert!(window.apply(Act::Hundred).draw);
    assert_eq!(window.view.percent((160, 40)), 100);
    let reply = window.apply(Act::Scroll(1, 0));
    assert!(reply.draw);
    assert_eq!(reply.tick, None);
    assert_eq!(window.view.center, (-2.0, 0.0));
}

#[test]
fn the_grey_keys_zoom() {
    let (_dir, mut window) = window(160, 40);
    assert!(window.apply(Act::Fill).draw);
    assert_eq!(window.view.auto, Auto::Fill);
    assert_eq!(window.view.percent((160, 40)), 50);
    window.apply(Act::Fit);
    assert_eq!(window.view.auto, Auto::Fit);
    window.apply(Act::Zoom(true));
    assert_eq!(window.view.percent((160, 40)), 38);
    window.apply(Act::Cycle);
    assert_eq!(window.view.auto, Auto::Fit);
    window.apply(Act::Auto);
    assert_eq!(window.view.auto, Auto::Off);
    assert!(window.apply(Act::Close).close);
    assert_eq!(window.apply(Act::Nothing), Reply::default());
}

#[test]
fn the_mouse_drags_and_closes() {
    let (_dir, mut window) = window(400, 400);
    window.apply(Act::Hundred);
    let event = |action, left, right| MouseEvent {
        x: 10,
        y: 5,
        left,
        right,
        middle: false,
        action,
        shift: false,
        ctrl: false,
        alt: false,
    };
    window.on_mouse(&event(MouseAction::Press, true, false));
    let mut moved = event(MouseAction::Move, true, false);
    moved.x = 13;
    moved.y = 4;
    assert!(window.on_mouse(&moved).draw);
    assert_eq!(window.view.center, (3.0, -2.0));
    window.on_mouse(&event(MouseAction::Release, false, false));
    assert!(!window.on_mouse(&moved).draw);
    let mut wheel = event(MouseAction::Wheel(1), false, false);
    wheel.shift = true;
    assert!(window.on_mouse(&wheel).draw);
    assert_eq!(window.view.zoom, 1.5);
    // U10d (the owner's choice): the middle button no longer switches the automatic zoom (`/` does);
    // where the program shows no picture over the monitor it is the window's own full screen.
    let mut middle = event(MouseAction::Press, false, false);
    middle.middle = true;
    let full = window.full;
    window.on_mouse(&middle);
    assert_eq!(window.view.auto, Auto::Off);
    assert_eq!((window.full, window.screen), (!full, false));
    let right = event(MouseAction::Press, false, true);
    assert!(window.on_mouse(&right).close);
}

/// U10d: the middle button over a monitor the program shows pictures on: the whole monitor, its
/// pixels every one of the picture's, the title line gone; the button again back, Esc closes (U12a).
#[test]
fn the_middle_button_shows_the_whole_monitor_and_esc_closes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    image::RgbaImage::from_pixel(8, 4, image::Rgba([200, 10, 10, 255]))
        .save(&path)
        .unwrap();
    let mut window = PictureWindow::new(&path);
    window.state.wait();
    window.screen_able = true;
    let mut middle = MouseEvent {
        x: 1,
        y: 1,
        left: false,
        right: false,
        middle: true,
        action: MouseAction::Press,
        shift: false,
        ctrl: false,
        alt: false,
    };
    assert!(window.on_mouse(&middle).draw);
    assert!(window.screen && !window.full);
    let graphics = nc_plugin_sdk::Graphics {
        cell: (8, 16),
        found: Some(nc_plugin_sdk::Protocol::Window),
        screen: Some((64, 40)),
    };
    window.mode = Mode::of(crate::config::Display::Auto, Some(graphics), Some((16, 5)));
    assert_eq!(
        window.mode,
        Mode::Screen {
            size: (64, 40),
            cell: (4, 8)
        }
    );
    window.resized(16, 5);
    assert_eq!(window.view.area, (64, 40));
    let shown = window.pixel_picture(16, 5).unwrap();
    assert_eq!(
        (shown.at, shown.cells, shown.size),
        ((0, 0), (16, 5), (64, 40))
    );
    assert_eq!(shown.protocol, Some(nc_plugin_sdk::Protocol::Screen));
    assert_eq!(shown.pixels.len(), 64 * 40 * 4);
    assert_eq!(&shown.pixels[..4], &[0, 0, 0, 255], "black around it");
    let middle_row = (20 * 64 + 32) * 4;
    assert_eq!(
        shown.pixels[middle_row], 200,
        "the picture fills the middle"
    );
    middle.action = MouseAction::Press;
    assert!(
        window.on_mouse(&middle).draw && !window.screen,
        "the button again back"
    );
    window.on_mouse(&middle);
    assert!(window.screen);
    // U12a (the owner's friend, 2026-12-11): Esc over the whole monitor closes the picture, as
    // PictureView's Esc does in its full screen (`PictureView_Display.cpp:2573`, `RequestTerminate`);
    // before, it came back to the window with its title line and a second Esc closed it.
    assert!(
        window.apply(Act::Close).close,
        "Esc closes from the whole monitor"
    );
}

#[test]
fn a_picture_still_decoding_ticks_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut window = PictureWindow::new(&dir.path().join("none.png"));
    assert_eq!(window.next_tick(), Some(POLL));
    assert_eq!(
        window.title(),
        "none.png  <image>  0\u{d7}0\u{d7}0b - Pictures"
    );
    window.state.wait();
    assert_eq!(window.next_tick(), None);
    assert_eq!(window.on_tick(), Reply::default());
}

#[test]
fn an_animation_plays_by_ticks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.gif");
    let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
    // A GIF keeps hundredths: 10 ms is its least, under the window's.
    for ms in [0u32, 10, 300] {
        let image = RgbaImage::from_pixel(2, 2, Rgba([9, 9, 9, 255]));
        let delay = image::Delay::from_numer_denom_ms(ms, 1);
        encoder
            .encode_frame(image::Frame::from_parts(image, 0, 0, delay))
            .unwrap();
    }
    drop(encoder);
    let mut window = PictureWindow::new(&path);
    let reply = loop {
        let reply = window.on_tick();
        if window.state.picture().is_some() {
            break reply;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert_eq!(window.frame, 0);
    assert_eq!(reply.tick, Some(DELAY));
    assert_eq!(window.on_tick().tick, Some(LEAST_DELAY));
    assert_eq!(window.frame, 1);
    assert_eq!(window.on_tick().tick, Some(300));
    assert_eq!(window.on_tick().tick, Some(DELAY));
    assert_eq!(window.frame, 0);
}

#[test]
fn in_pixels_the_view_is_the_terminals_and_the_cells_stay_blank() {
    let (_dir, mut window) = window(160, 40);
    window.mode = Mode::of(
        crate::config::Display::Auto,
        Some(nc_plugin_sdk::Graphics {
            cell: (4, 8),
            found: Some(nc_plugin_sdk::Protocol::Sixel),
            screen: None,
        }),
        None,
    );
    window.resized(40, 10);
    assert_eq!(window.view.area, (160, 80));
    let mut buffer = vec![nc_plugin_sdk::api::NcCell::BLANK; 40 * 10];
    let mut cells = Cells::new(40, 10, &mut buffer);
    window.draw_cells(&mut cells);
    assert!(buffer.iter().all(|cell| cell.bg == buffer[0].bg), "blank");
    assert!(window.title().contains("(image:PNG:sixel)"));
    // Fitted at 100%: 160 x 40 pixels in rows 3 to 7 of 8 pixels each.
    let picture = window.pixel_picture(40, 10).unwrap();
    assert_eq!(picture.at, (0, 2));
    assert_eq!(picture.cells, (40, 6));
    assert_eq!(picture.size, (160, 48));
    assert_eq!(picture.protocol, None);
    let again = window.pixel_picture(40, 10).unwrap();
    assert_eq!(again.key, picture.key, "kept while nothing changed");
    window.apply(Act::Zoom(true));
    assert_ne!(window.pixel_picture(40, 10).unwrap().key, picture.key);
}

#[test]
fn in_cells_there_is_no_picture_in_pixels() {
    let (_dir, mut window) = window(16, 4);
    assert!(window.pixel_picture(40, 10).is_none());
}
