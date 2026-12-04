use std::fs::File;

use image::{Rgba, RgbaImage};
use nc_plugin_sdk::{MouseAction, MouseEvent};

use super::*;
use crate::keys::Act;

/// A folder of a.png (80 x 40), b.txt, c.png (60 x 40), d.gif (three frames), e.tif (two pages).
fn folder() -> (tempfile::TempDir, Vec<Item>) {
    let dir = tempfile::tempdir().unwrap();
    let png = |name: &str, width: u32| {
        RgbaImage::from_pixel(width, 40, Rgba([1, 2, 3, 255]))
            .save(dir.path().join(name))
            .unwrap();
    };
    png("a.png", 80);
    std::fs::write(dir.path().join("b.txt"), "text").unwrap();
    png("c.png", 60);
    let mut gif =
        image::codecs::gif::GifEncoder::new(File::create(dir.path().join("d.gif")).unwrap());
    for _ in 0..3 {
        let frame = RgbaImage::from_pixel(2, 2, Rgba([9, 9, 9, 255]));
        let delay = image::Delay::from_numer_denom_ms(100, 1);
        gif.encode_frame(image::Frame::from_parts(frame, 0, 0, delay))
            .unwrap();
    }
    drop(gif);
    let mut tiff =
        tiff::encoder::TiffEncoder::new(File::create(dir.path().join("e.tif")).unwrap()).unwrap();
    tiff.write_image::<tiff::encoder::colortype::RGB8>(2, 1, &[1, 2, 3, 4, 5, 6])
        .unwrap();
    tiff.write_image::<tiff::encoder::colortype::Gray8>(1, 3, &[9, 8, 7])
        .unwrap();
    drop(tiff);
    let items = ["a.png", "b.txt", "c.png", "d.gif", "e.tif"]
        .iter()
        .map(|name| Item {
            path: dir.path().join(name),
            name: (*name).to_string(),
            marked: false,
        })
        .collect();
    (dir, items)
}

fn window_at(items: Vec<Item>, at: usize, config: Config) -> PictureWindow {
    let files = Files { items, at };
    let mut window = PictureWindow::with(files, config);
    window.full = true;
    window.resized(40, 10);
    settle(&mut window);
    window
}

/// Ticks until the picture is decoded.
fn settle(window: &mut PictureWindow) {
    while matches!(window.state, State::Loading(..)) {
        window.on_tick();
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn shown(window: &PictureWindow) -> &str {
    window.files.current().map_or("", |item| item.name.as_str())
}

#[test]
fn next_and_previous_skip_what_is_no_picture() {
    let (_dir, items) = folder();
    let mut window = window_at(items, 0, Config::default());
    assert!(window.apply(Act::Go(Go::Next, false)).draw);
    assert_eq!(shown(&window), "c.png");
    window.apply(Act::Go(Go::Last, false));
    assert_eq!(shown(&window), "e.tif");
    assert_eq!(window.apply(Act::Go(Go::Next, false)), Reply::default());
    window.apply(Act::Go(Go::First, false));
    assert_eq!(shown(&window), "a.png");
    window.apply(Act::Go(Go::Previous, false));
    assert_eq!(shown(&window), "a.png");
}

#[test]
fn loop_jumping_goes_round_and_ignored_or_off_formats_are_skipped() {
    let (_dir, items) = folder();
    let config = Config {
        loop_jump: true,
        off: vec!["GIF".to_string()],
        ignored: vec!["tif".to_string()],
        ..Config::default()
    };
    let mut window = window_at(items, 2, config);
    window.apply(Act::Go(Go::Next, false));
    assert_eq!(shown(&window), "a.png");
    window.apply(Act::Go(Go::Previous, false));
    assert_eq!(shown(&window), "c.png");
    assert!(!is_picture(&window.config, &window.files.items[1].path));
}

#[test]
fn a_file_named_as_a_picture_that_is_none_is_no_picture() {
    let (dir, items) = folder();
    let config = Config::default();
    let fake = dir.path().join("notes.jpg");
    std::fs::write(&fake, "Just text, named as a photo.").unwrap();
    assert_eq!(
        decode::format_of(&fake),
        Some(image::ImageFormat::Jpeg),
        "its name alone tells a format"
    );
    assert!(!is_picture(&config, &fake), "its head is no JPEG's");
    assert!(is_picture(&config, &items[0].path), "a real one still is");
    let empty = dir.path().join("empty.png");
    std::fs::write(&empty, "").unwrap();
    assert!(!is_picture(&config, &empty));
}

#[test]
fn the_next_picture_is_decoded_ahead() {
    let (_dir, items) = folder();
    let mut window = window_at(items, 0, Config::default());
    let ahead = window.ahead.as_ref().map(|(path, _)| path.clone());
    assert_eq!(ahead, Some(window.files.items[2].path.clone()));
    window.apply(Act::Go(Go::Next, false));
    let ahead = window.ahead.as_ref().map(|(path, _)| path.clone());
    assert_eq!(ahead, Some(window.files.items[3].path.clone()));
    let config = Config {
        ahead: false,
        ..Config::default()
    };
    let (_other, items) = folder();
    assert!(window_at(items, 0, config).ahead.is_none());
}

#[test]
fn the_zoom_kept_between_pictures_as_the_settings_say() {
    let (_dir, items) = folder();
    let mut window = window_at(items.clone(), 0, Config::default());
    window.apply(Act::Hundred);
    window.apply(Act::Scroll(1, 0));
    assert_eq!(window.view.center, (-2.0, 0.0));
    window.apply(Act::Go(Go::Next, false));
    assert_eq!(
        (window.view.auto, window.view.center),
        (Auto::Off, (-2.0, 0.0))
    );
    for (keep, auto, center) in [
        (Keep::Nothing, Auto::Fit, (0.0, 0.0)),
        (Keep::Zoom, Auto::Off, (0.0, 0.0)),
    ] {
        let config = Config {
            keep,
            ..Config::default()
        };
        let mut window = window_at(items.clone(), 0, config);
        window.apply(Act::Hundred);
        window.apply(Act::Scroll(1, 0));
        window.apply(Act::Go(Go::Next, false));
        assert_eq!((window.view.auto, window.view.center), (auto, center));
    }
}

#[test]
fn from_the_edges_the_corner_stays() {
    let (_dir, items) = folder();
    let config = Config {
        keep: Keep::Edges,
        free_position: true,
        ..Config::default()
    };
    let mut window = window_at(items, 0, config);
    window.apply(Act::Hundred);
    window.apply(Act::Scroll(1, 0));
    let corner = window.view.placed((80, 40)).0;
    window.apply(Act::Go(Go::Next, false));
    settle(&mut window);
    assert_eq!(window.view.placed((60, 40)).0, corner);
}

#[test]
fn ctrl_steps_an_animations_frames_and_stops_it() {
    let (_dir, items) = folder();
    let mut window = window_at(items, 3, Config::default());
    assert!(window.playing);
    window.apply(Act::Go(Go::Next, true));
    assert_eq!((window.frame, window.playing), (1, false));
    window.apply(Act::Go(Go::Last, true));
    assert_eq!(window.frame, 2);
    assert_eq!(window.apply(Act::Go(Go::Next, true)), Reply::default());
    window.apply(Act::Space(true));
    assert_eq!(window.frame, 2);
    window.apply(Act::Go(Go::First, true));
    assert_eq!(window.frame, 0);
    assert_eq!(window.apply(Act::Go(Go::Previous, true)), Reply::default());
    assert_eq!(window.next_tick(), None);
}

#[test]
fn ctrl_goes_through_a_tiffs_pages() {
    let (_dir, items) = folder();
    let mut window = window_at(items, 4, Config::default());
    window.apply(Act::Go(Go::Next, true));
    settle(&mut window);
    assert_eq!(window.state.picture().map(|p| p.page), Some(1));
    assert_eq!(window.facts().pages, 2);
    window.apply(Act::Go(Go::First, true));
    settle(&mut window);
    assert_eq!(window.state.picture().map(|p| p.page), Some(0));
    assert_eq!(window.apply(Act::Go(Go::Previous, true)), Reply::default());
}

#[test]
fn a_page_number_typed_goes_there() {
    let (_dir, items) = folder();
    let mut window = window_at(items, 3, Config::default());
    window.apply(Act::Digit(3));
    assert_eq!(window.goto.map(|(number, _)| number), Some(3));
    assert!(window.next_tick().is_some_and(|tick| tick <= GOTO_WAIT));
    window.go_to_typed();
    assert_eq!(window.frame, 2);
    assert_eq!(window.goto, None);
    window.apply(Act::Digit(0));
    window.apply(Act::Digit(1));
    assert_eq!(window.goto.map(|(number, _)| number), Some(1));
    window.goto = window.goto.map(|(n, at)| (n, at - Duration::from_secs(3)));
    window.on_tick();
    assert_eq!(window.frame, 0);
    window.apply(Act::Digit(5));
    window.apply(Act::Scroll(1, 0));
    assert_eq!(window.goto, None);
}

#[test]
fn marks_go_to_the_panel() {
    let (_dir, items) = folder();
    let mut window = window_at(items, 0, Config::default());
    window.apply(Act::Mark(true));
    assert!(window.files.items[0].marked);
    assert!(window.facts().marked);
    assert!(window.title().starts_with("* "));
    window.apply(Act::Mark(false));
    assert_eq!(
        window.marks,
        vec![("a.png".to_string(), true), ("a.png".to_string(), false)]
    );
    window.marks.clear();
    window.apply(Act::Space(false));
    assert!(window.marks.is_empty());
    assert_eq!(shown(&window), "c.png");
    window.config.mark_by_space = true;
    window.apply(Act::Space(false));
    assert_eq!(window.marks, vec![("c.png".to_string(), true)]);
    assert_eq!(shown(&window), "d.gif");
}

#[test]
fn the_wheel_goes_through_the_files() {
    let (_dir, items) = folder();
    let mut window = window_at(items, 0, Config::default());
    let wheel = |notches, ctrl| MouseEvent {
        x: 5,
        y: 5,
        left: false,
        right: false,
        middle: false,
        action: MouseAction::Wheel(notches),
        shift: false,
        ctrl,
        alt: false,
    };
    window.on_mouse(&wheel(-1, false));
    assert_eq!(shown(&window), "c.png");
    window.on_mouse(&wheel(1, false));
    assert_eq!(shown(&window), "a.png");
    settle(&mut window);
    let mut alt = wheel(1, false);
    alt.alt = true;
    assert!(window.on_mouse(&alt).draw);
    assert_eq!(window.view.auto, Auto::Off);
    assert_eq!(shown(&window), "a.png");
    let double = MouseEvent {
        action: MouseAction::Double,
        ..wheel(0, false)
    };
    window.on_mouse(&double);
    assert!(!window.full);
}

#[test]
fn f5_decodes_the_picture_again() {
    let (_dir, items) = folder();
    let mut window = window_at(items, 0, Config::default());
    assert!(window.apply(Act::Reload).draw);
    assert!(matches!(window.state, State::Loading(..)));
    settle(&mut window);
    assert!(window.state.picture().is_some());
}
