use std::fs::File;

use image::{Rgba, RgbaImage};
use nc_plugin_sdk::{MouseAction, MouseEvent};

use super::*;
use crate::files::Files;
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
            place: Default::default(),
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

/// U11c: a RAW's preview shown first; its full picture, larger, stands as large as the preview stood
/// (a zoom set by hand kept to the eye), and is polled for meanwhile.
#[test]
fn the_full_picture_after_its_preview_keeps_its_size_on_the_screen() {
    let (_dir, items) = folder();
    let config = Config {
        ahead: false,
        ..Config::default()
    };
    let mut window = window_at(items, 0, config);
    let picture = |width: u32| crate::decode::Picture {
        format: "RAW".to_string(),
        frames: vec![crate::decode::Frame {
            width,
            height: 40,
            rgba: vec![0; width as usize * 40 * 4],
            delay: 0,
        }],
        page: 0,
        pages: 1,
        bits: 24,
        millis: u64::from(width),
    };
    let (sender, state) = State::fed();
    window.state = state;
    window.view.auto = Auto::Off;
    window.view.zoom = 2.0;
    sender.send((Ok(picture(80)), false)).unwrap();
    window.on_tick();
    assert!(matches!(window.state, State::Rough(..)));
    assert_eq!(window.view.zoom, 2.0);
    assert_eq!(
        window.next_tick(),
        Some(crate::window::POLL),
        "the full one polled for"
    );
    sender.send((Ok(picture(320)), true)).unwrap();
    window.on_tick();
    assert!(matches!(&window.state, State::Ready(p) if p.width() == 320));
    assert_eq!(
        window.view.zoom, 0.5,
        "80 pixels at 200% stand as 320 at 50%"
    );
}

fn shown(window: &PictureWindow) -> &str {
    window.files.current().map_or("", |item| item.name.as_str())
}

/// The owner's friend (U10a): going to the next picture showed a black screen with "Decoding" until it
/// was decoded. The picture before stays, in cells and in pixels, with its own view, until the next one
/// is decoded; the title line tells the decode only once it has taken long.
#[test]
fn the_picture_before_stays_until_the_next_is_decoded() {
    let (_dir, items) = folder();
    let config = Config {
        ahead: false,
        ..Config::default()
    };
    let mut window = window_at(items, 0, config);
    window.full = false;
    window.resized(40, 10);
    let draw = |window: &PictureWindow| {
        let mut buffer = vec![nc_plugin_sdk::api::NcCell::BLANK; 40 * 10];
        window.draw_cells(&mut nc_plugin_sdk::Frame::new(40, 10, &mut buffer));
        buffer
    };
    let before = draw(&window);
    let view = window.view;
    window.view.zoom = 3.0;
    window.view.auto = Auto::Off;
    window.apply(Act::Go(Go::Next, false));
    assert!(matches!(window.state, State::Loading(..)));
    assert_eq!(shown(&window), "c.png");
    let (picture, _, kept, path) = window.on_screen().unwrap();
    assert_eq!((picture.width(), path.ends_with("a.png")), (80, true));
    assert_eq!(kept.zoom, 3.0, "the view it was shown with");
    window.view = view;
    window.previous.as_mut().unwrap().view = view;
    assert_eq!(
        draw(&window)[40..],
        before[40..],
        "the same cells, no black screen"
    );
    assert_eq!(window.title_line(), window.title());
    if let State::Loading(_, started) = &mut window.state {
        *started -= Duration::from_millis(u64::try_from(crate::window::QUIET).unwrap());
    }
    assert!(window.title_line().starts_with("Decoding c.png... "));
    window.mode = crate::pixels::Mode::of(
        crate::config::Display::Auto,
        Some(nc_plugin_sdk::Graphics {
            cell: (4, 8),
            found: Some(nc_plugin_sdk::Protocol::Sixel),
            screen: None,
        }),
        None,
    );
    window.resized(40, 10);
    assert!(window.pixel_picture(40, 10).is_some(), "in pixels too");
    settle(&mut window);
    assert!(window.previous.is_none());
    assert_eq!(window.on_screen().unwrap().0.width(), 60);
    // A state that is no decode keeps nothing of the one before.
    window.replace_state(State::Failed("broken".to_string()), view);
    assert!(window.previous.is_none() && window.on_screen().is_none());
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

/// U11d: a picture gone back to is shown at once - kept decoded from before, not decoded again.
#[test]
fn going_back_shows_the_picture_before_at_once() {
    let (_dir, items) = folder();
    let mut window = window_at(items, 0, Config::default());
    window.apply(Act::Go(Go::Next, false));
    settle(&mut window);
    assert_eq!(shown(&window), "c.png");
    let a = window.files.items[0].path.clone();
    assert!(window.kept.iter().any(|kept| kept.path == a), "a.png kept");
    window.apply(Act::Go(Go::Previous, false));
    assert_eq!(shown(&window), "a.png");
    assert!(
        matches!(&window.state, State::Ready(p) if p.width() == 80),
        "shown at once: {:?}",
        window.state
    );
    let c = window.files.items[2].path.clone();
    assert!(window.kept.iter().any(|kept| kept.path == c), "c.png kept");
    assert!(
        !window.kept.iter().any(|kept| kept.path == a),
        "the one shown is not"
    );
    window.apply(Act::Go(Go::Next, false));
    assert!(matches!(&window.state, State::Ready(p) if p.width() == 60));
}

/// U11d: a picture left while the next decodes is taken back from the screen; nothing is kept when
/// the settings decode nothing ahead.
#[test]
fn the_picture_still_on_the_screen_is_taken_back() {
    let (_dir, items) = folder();
    let config = Config {
        ahead: false,
        ..Config::default()
    };
    let mut window = window_at(items, 0, config);
    window.apply(Act::Go(Go::Next, false));
    assert!(matches!(window.state, State::Loading(..)));
    window.apply(Act::Go(Go::Previous, false));
    assert_eq!(shown(&window), "a.png");
    assert!(matches!(&window.state, State::Ready(p) if p.width() == 80));
    assert!(window.previous.is_none());
    settle(&mut window);
    window.apply(Act::Go(Go::Next, false));
    settle(&mut window);
    assert!(window.kept.is_empty(), "the settings keep nothing");
}

/// U11d: the oldest pictures let go past the most kept or their bytes; the latest stays whatever it
/// takes.
#[test]
fn kept_pictures_are_trimmed_oldest_first() {
    let picture = |bytes: usize| {
        State::Ready(crate::decode::Picture {
            format: "PNG".to_string(),
            frames: vec![crate::decode::Frame {
                width: 1,
                height: 1,
                rgba: vec![0; bytes],
                delay: 0,
            }],
            page: 0,
            pages: 1,
            bits: 32,
            millis: 0,
        })
    };
    let names = |kept: &[Kept]| -> Vec<String> {
        kept.iter()
            .map(|kept| kept.path.to_string_lossy().into_owned())
            .collect()
    };
    let one = |name: &str, bytes: usize| Kept {
        path: PathBuf::from(name),
        state: picture(bytes),
        stamp: None,
    };
    let mut kept: Vec<Kept> = ["a", "b", "c"].iter().map(|name| one(name, 10)).collect();
    trim(&mut kept, 2, 100);
    assert_eq!(names(&kept), ["b", "c"]);
    kept.push(one("d", 85));
    trim(&mut kept, 4, 100);
    assert_eq!(names(&kept), ["c", "d"], "95 bytes fit, 105 do not");
    kept.push(one("e", 500));
    trim(&mut kept, 4, 100);
    assert_eq!(names(&kept), ["e"], "the latest stays alone");
    assert_eq!((KEPT, KEPT_BYTES), (4, 1 << 30));
}

/// Review of U11d: a picture rewritten while away is decoded anew; pictures passed while they still
/// decoded are not kept (held PgDn, review I7).
#[test]
fn a_kept_picture_rewritten_or_still_decoding_is_not_taken() {
    let (dir, items) = folder();
    let mut window = window_at(items, 0, Config::default());
    window.apply(Act::Go(Go::Next, false));
    settle(&mut window);
    let a = window.files.items[0].path.clone();
    assert!(window.kept.iter().any(|kept| kept.path == a));
    RgbaImage::from_pixel(30, 40, Rgba([5, 5, 5, 255]))
        .save(dir.path().join("a.png"))
        .unwrap();
    window.kept[0].stamp = window.kept[0]
        .stamp
        .map(|(length, time)| (length + 1, time));
    window.apply(Act::Go(Go::Previous, false));
    assert!(matches!(window.state, State::Loading(..)), "decoded anew");
    settle(&mut window);
    assert_eq!(window.state.picture().map(|p| p.width()), Some(30));
    let (_dir2, items) = folder();
    let mut window = window_at(items, 0, Config::default());
    let c = window.files.items[2].path.clone();
    let (sender, loading) = State::fed();
    window.keep(c.clone(), loading);
    assert!(window.kept.is_empty(), "one still decoding is let go");
    drop(sender);
}

/// Review of U11c: a RAW left before its full picture came keeps waiting for it; the zoom chosen by
/// hand stays for the next picture, not the one the full picture was shown at.
#[test]
fn a_preview_left_keeps_its_full_picture_and_the_zoom_stays() {
    let (_dir, items) = folder();
    let config = Config {
        ahead: false,
        ..Config::default()
    };
    let mut window = window_at(items, 0, config);
    let picture = |width: u32| crate::decode::Picture {
        format: "RAW".to_string(),
        frames: vec![crate::decode::Frame {
            width,
            height: 40,
            rgba: vec![0; width as usize * 40 * 4],
            delay: 0,
        }],
        page: 0,
        pages: 1,
        bits: 24,
        millis: u64::from(width),
    };
    let (sender, state) = State::fed();
    window.state = state;
    sender.send((Ok(picture(80)), false)).unwrap();
    window.on_tick();
    assert!(matches!(window.state, State::Rough(..)));
    window.apply(Act::Go(Go::Next, false));
    let before = window.previous.take().expect("the preview on the screen");
    let (_, mut kept) = before.into_state();
    assert!(matches!(kept, State::Rough(..)), "still waiting: {kept:?}");
    sender.send((Ok(picture(320)), true)).unwrap();
    assert!(kept.poll());
    assert!(matches!(&kept, State::Ready(p) if p.width() == 320));
    // The zoom: 200% by hand, the full picture at 50%, the next picture at 200% again.
    let (sender, state) = State::fed();
    window.state = state;
    window.view.auto = Auto::Off;
    window.view.zoom = 2.0;
    sender.send((Ok(picture(80)), false)).unwrap();
    window.on_tick();
    sender.send((Ok(picture(320)), true)).unwrap();
    window.on_tick();
    assert_eq!(window.view.zoom, 0.5);
    window.apply(Act::Go(Go::Previous, false));
    assert_eq!(window.view.zoom, 2.0, "the zoom chosen");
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
