use std::path::PathBuf;

use nc_plugin_sdk::api::NcCell;

use super::*;

fn facts() -> Facts {
    Facts {
        name: "cat.png".to_string(),
        width: 4,
        height: 2,
        bits: 24,
        format: "PNG".to_string(),
        pages: 1,
        zoom: 100,
        millis: 5,
        ..Facts::default()
    }
}

#[test]
fn a_line_is_placed_by_its_first_mark() {
    let f = facts();
    assert_eq!(placed("ab \\N", &f, 20), ("ab cat.png".to_string(), 0));
    assert_eq!(placed("$\\N", &f, 20), ("cat.png".to_string(), 6));
    assert_eq!(placed("#\\N", &f, 20), ("cat.png".to_string(), 13));
    assert_eq!(placed("#\\N", &f, 5), ("cat.p".to_string(), 0));
}

#[test]
fn a_low_area_has_no_lines() {
    assert_eq!(quick_rows(6), 0);
    assert_eq!(quick_rows(7), 2);
}

#[test]
fn the_quick_lines_take_the_bottom_rows() {
    let mut buffer = vec![NcCell::BLANK; 10 * 7];
    let mut cells = Cells::new(10, 7, &mut buffer);
    let lines = ["$x".to_string(), "\\W".to_string(), "#\\H".to_string()];
    draw_quick(&mut cells, &lines, &facts());
    let at = |x: usize, y: usize| char::from_u32(buffer[y * 10 + x].ch).unwrap_or('?');
    assert_eq!(at(0, 5), '\u{2500}');
    assert_eq!(at(4, 5), 'x');
    assert_eq!(at(0, 6), '4');
    assert_eq!(at(9, 6), '2');
    assert_eq!(buffer[0], NcCell::BLANK);
}

#[test]
fn the_facts_come_from_the_picture_or_the_head() {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("p.png");
    image::RgbImage::new(3, 2).save(&path).unwrap();
    let mut state = State::start(path.clone(), 0);
    let early = facts_of(&path, &state, 50, Some(((3, 2), 24)));
    assert!(early.decoding);
    assert_eq!((early.width, early.height, early.bits), (3, 2, 24));
    state.wait();
    let f = facts_of(&path, &state, 50, None);
    assert!(!f.decoding);
    assert_eq!(f.name, "p.png");
    assert!(f.folder.ends_with(std::path::MAIN_SEPARATOR));
    assert_eq!((f.width, f.height, f.bits), (3, 2, 24));
    assert_eq!(f.format, "PNG");
    assert_eq!((f.page, f.pages, f.animated), (0, 1, false));
    assert_eq!(f.zoom, 50);
}
