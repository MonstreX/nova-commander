//! U13a: the window going through an archive's panel, the program's copies played by a closure.

use std::cell::RefCell;
use std::time::Duration;

use image::{Rgba, RgbaImage};

use super::*;
use crate::loader::State;

/// An archive's panel of a.png, b.txt, c.png, d.png (its bytes no picture's) and e.png, their copies in
/// a folder, `a.png` the one opened.
fn window(ahead: bool) -> (tempfile::TempDir, PictureWindow) {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.png", "c.png", "e.png"] {
        RgbaImage::from_pixel(8, 4, Rgba([1, 2, 3, 255]))
            .save(dir.path().join(name))
            .unwrap();
    }
    std::fs::write(dir.path().join("d.png"), "no picture").unwrap();
    let mut items: Vec<Item> = ["a.png", "b.txt", "c.png", "d.png", "e.png"]
        .iter()
        .map(|name| Item {
            path: PathBuf::from(name),
            name: (*name).to_string(),
            marked: false,
            place: Place::Panel,
        })
        .collect();
    let shown = dir.path().join("a.png");
    put_copy(&mut items, Some("a.png"), &shown);
    let files = Files::of_panel(items, &shown);
    assert_eq!((files.items.len(), files.at), (5, 0), "found in the panel");
    let config = Config {
        ahead,
        ..Config::default()
    };
    let mut window = PictureWindow::with(files, config);
    window.resized(40, 10);
    settle(&mut window);
    (dir, window)
}

fn settle(window: &mut PictureWindow) {
    while matches!(window.state, State::Loading(..)) {
        window.on_tick();
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn the_next_picture_comes_once_it_is_copied() {
    let (dir, mut window) = window(false);
    let reply = window.go(Go::Next, false);
    assert!(reply.tick.is_some_and(|tick| tick <= POLL), "asked soon");
    assert_eq!(window.files.at, 0, "the one shown stays");
    assert_eq!(window.wanted.map(|wanted| wanted.at), Some(2), "no text");
    assert!(window.fetch(&|_| PanelFile::Copying).is_none());
    assert_eq!(window.files.at, 0);
    assert!(window.wanted.is_some(), "still waited for");
    let copy = dir.path().join("c.png");
    let asked = RefCell::new(Vec::new());
    let came = window.fetch(&|name| {
        asked.borrow_mut().push(name.to_string());
        PanelFile::Here(copy.clone())
    });
    assert!(came.is_some(), "drawn anew");
    assert_eq!(*asked.borrow(), ["c.png"], "by its name in the panel");
    assert_eq!(window.files.at, 2);
    assert_eq!(window.path, copy);
    assert_eq!(window.wanted, None);
    // Back to the one the window opened with: at hand, nothing asked for.
    window.go(Go::Previous, false);
    assert_eq!((window.files.at, window.wanted), (0, None));
}

/// What has a picture's name only, or cannot be copied, is passed by the way the key led.
#[test]
fn what_is_no_picture_or_cannot_be_copied_is_passed_by() {
    let (dir, mut window) = window(false);
    window.files.at = 2;
    window.go(Go::Next, false);
    assert_eq!(window.wanted.map(|wanted| wanted.at), Some(3));
    let fake = dir.path().join("d.png");
    assert!(window.fetch(&|_| PanelFile::Here(fake.clone())).is_some());
    assert_eq!(window.files.items[3].place, Place::Never);
    assert_eq!(window.notice_shown(), None, "no word about it");
    assert_eq!(window.wanted.map(|wanted| wanted.at), Some(4), "on");
    assert!(window.fetch(&|_| PanelFile::Lost).is_some());
    assert_eq!(window.files.items[4].place, Place::Never);
    assert!(
        window
            .notice_shown()
            .is_some_and(|told| told.contains("e.png")),
        "told"
    );
    assert_eq!(window.wanted, None, "nothing after it");
    assert_eq!(window.files.at, 2, "the one shown stays");
}

#[test]
fn a_key_meanwhile_leads_elsewhere() {
    let (_dir, mut window) = window(false);
    window.go(Go::Next, false);
    assert!(window.wanted.is_some());
    window.go(Go::First, false);
    assert_eq!(window.wanted, None, "already on the first");
    assert_eq!(window.copy_tick(), None, "nothing waited for");
}

#[test]
fn the_one_after_is_copied_and_decoded_ahead() {
    let (dir, mut window) = window(true);
    window.decode_ahead(Go::Next);
    assert_eq!(window.ahead_wanted, Some((2, Go::Next)));
    assert!(window.ahead.is_none());
    assert_eq!(window.copy_tick(), Some(POLL));
    let copy = dir.path().join("c.png");
    assert!(
        window.fetch(&|_| PanelFile::Here(copy.clone())).is_none(),
        "nothing to draw"
    );
    assert_eq!(window.ahead_wanted, None);
    assert_eq!(
        window.ahead.as_ref().map(|(path, _)| path.clone()),
        Some(copy)
    );
    window.go(Go::Next, false);
    assert_eq!((window.files.at, window.wanted), (2, None), "at once");
}

/// A copy the program let go (the window keeps the last ones) is asked for again.
#[test]
fn a_copy_gone_is_asked_for_again() {
    let (dir, mut window) = window(false);
    window.files.items[2].place = Place::Copy;
    window.files.items[2].path = dir.path().join("gone").join("c.png");
    window.go(Go::Next, false);
    assert_eq!(window.wanted.map(|wanted| wanted.at), Some(2));
    assert_eq!(window.files.at, 0);
}

/// The title tells a copy that takes long.
#[test]
fn a_long_copy_is_told_in_the_title() {
    let (_dir, mut window) = window(false);
    window.go(Go::Next, false);
    assert_eq!(window.copying_text(), None, "not at once");
    let copying = |_: &str| PanelFile::Copying;
    assert!(!window.tick_fetching(&copying).draw, "nothing new");
    if let Some(wanted) = &mut window.wanted {
        wanted.since = Instant::now().checked_sub(Duration::from_secs(3)).unwrap();
    }
    assert!(
        window
            .copying_text()
            .is_some_and(|told| told.contains("c.png"))
    );
    assert!(window.tick_fetching(&copying).draw, "its seconds go on");
    let reply = window.go(Go::Previous, false);
    assert!(reply.draw, "nowhere to go: the word goes");
    assert_eq!(window.copying_text(), None);
}

/// Only the item under the cursor, of the copy's own name, is the file opened.
#[test]
fn the_copy_takes_its_own_items_place() {
    let item = |name: &str, place| Item {
        path: PathBuf::from(name),
        name: name.to_string(),
        marked: false,
        place,
    };
    let copy = Path::new("/copies/a.png");
    let mut other = vec![item("a.png", Place::Panel), item("b.png", Place::Panel)];
    put_copy(&mut other, Some("b.png"), copy);
    assert!(other.iter().all(|item| item.place == Place::Panel));
    put_copy(&mut other, Some("a.png"), copy);
    assert_eq!(other[0].place, Place::Disk);
    assert_eq!(other[0].path, copy);
    let mut disk = vec![item("a.png", Place::Disk)];
    put_copy(&mut disk, Some("a.png"), copy);
    assert_eq!(disk[0].path, Path::new("a.png"), "a disk's keeps its own");
}
