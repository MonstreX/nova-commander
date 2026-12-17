use super::*;

fn files(at: usize) -> Files {
    let items = ["a.png", "b.txt", "c.png", "d.png", "e.zip"]
        .iter()
        .map(|name| Item {
            path: PathBuf::from(format!("/f/{name}")),
            name: (*name).to_string(),
            marked: false,
            place: Place::Disk,
        })
        .collect();
    Files { items, at }
}

fn png(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "png")
}

fn pictures(item: &Item) -> bool {
    png(&item.path)
}

#[test]
fn next_and_previous_skip_what_is_no_picture() {
    let f = files(0);
    assert_eq!(f.find(Go::Next, false, &pictures), Some(2));
    let f = files(2);
    assert_eq!(f.find(Go::Next, false, &pictures), Some(3));
    assert_eq!(f.find(Go::Previous, false, &pictures), Some(0));
}

#[test]
fn past_the_ends_only_with_loop_jumping() {
    let f = files(3);
    assert_eq!(f.find(Go::Next, false, &pictures), None);
    assert_eq!(f.find(Go::Next, true, &pictures), Some(0));
    let f = files(0);
    assert_eq!(f.find(Go::Previous, false, &pictures), None);
    assert_eq!(f.find(Go::Previous, true, &pictures), Some(3));
}

#[test]
fn the_first_and_the_last_picture() {
    let f = files(2);
    assert_eq!(f.find(Go::First, false, &pictures), Some(0));
    assert_eq!(f.find(Go::Last, false, &pictures), Some(3));
    let f = files(0);
    assert_eq!(f.find(Go::First, true, &pictures), None);
    let f = files(3);
    assert_eq!(f.find(Go::Last, true, &pictures), None);
}

#[test]
fn a_file_not_in_the_panel_is_shown_alone() {
    let f = Files::of_panel(files(0).items, Path::new("/f/c.png"));
    assert_eq!(f.at, 2);
    assert_eq!(f.index(&|_| true), (3, 5));
    assert_eq!(f.index(&png), (2, 3));
    let f = Files::of_panel(files(0).items, Path::new("/g/x.png"));
    assert_eq!(f.items.len(), 1);
    assert_eq!(f.current().map(|item| item.name.as_str()), Some("x.png"));
    assert_eq!(f.find(Go::Next, true, &pictures), None);
}
