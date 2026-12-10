use std::time::Duration;

use super::*;
use crate::keys::{Act, act};
use crate::window::Previous;

fn frame() -> Frame {
    Frame {
        width: 2,
        height: 1,
        rgba: vec![255, 0, 0, 255, 0, 0, 255, 128],
        delay: 0,
    }
}

/// U10b: the picture's PNG decodes back to its pixels, alpha kept.
#[test]
fn the_png_is_the_pictures_pixels() {
    let png = png_of(&frame()).unwrap();
    let back = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .unwrap()
        .to_rgba8();
    assert_eq!(back.dimensions(), (2, 1));
    assert_eq!(back.into_raw(), frame().rgba);
}

#[test]
fn ctrl_c_and_ctrl_ins_copy() {
    assert_eq!(act("Ctrl+C"), Act::Copy);
    assert_eq!(act("Ctrl+Ins"), Act::Copy);
    assert_eq!(act("Ins"), Act::Mark(true), "Ins alone still marks");
}

/// The frame copied is the one decoded, the page's or the animation's frame shown; none while the
/// next decodes over the picture before; the notice lasts its while and asks a tick for its end.
#[test]
fn the_frame_shown_is_copied_and_the_notice_ends() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    image::RgbaImage::from_pixel(3, 2, image::Rgba([1, 2, 3, 255]))
        .save(&path)
        .unwrap();
    let mut window = PictureWindow::new(&path);
    assert!(window.frame_shown().is_none(), "still decoding");
    window.state.wait();
    assert_eq!(
        window.frame_shown().map(|f| (f.width, f.height)),
        Some((3, 2))
    );
    let view = window.view;
    let loading = crate::loader::State::start(path.clone(), 0);
    window.replace_state(loading, view);
    assert!(matches!(window.previous, Some(Previous { .. })));
    assert!(
        window.frame_shown().is_none(),
        "the picture before is not copied"
    );
    window.notice = Some(("a.png copied".to_string(), std::time::Instant::now()));
    assert_eq!(window.title_line(), "a.png copied");
    assert!(window.next_tick().is_some_and(|tick| tick <= 2000));
    let past = std::time::Instant::now() - Duration::from_millis(u64::try_from(NOTICE).unwrap());
    window.notice = Some(("a.png copied".to_string(), past));
    assert_eq!(window.notice_shown(), None);
    window.state.wait();
    assert!(window.on_tick().draw);
    assert!(window.notice.is_none(), "cleared at its end");
}
