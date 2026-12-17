//! U13a: files copied behind the screen - here from a folder of the disk, whose provider reads them as
//! any other's are read.

use super::*;

fn folder(names: &[&str]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    for name in names {
        std::fs::write(folder.path().join(name), name).unwrap();
    }
    folder
}

fn at(folder: &tempfile::TempDir, name: &str) -> VfsPath {
    VfsPath::local(folder.path().join(name))
}

/// Looked at until it is no longer copied.
fn settled(mut look: impl FnMut() -> Copied) -> Copied {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match look() {
            Copied::Copying(_) => assert!(Instant::now() < deadline, "not copied in time"),
            stands => return stands,
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Waits until `gone` is deleted.
fn until_gone(gone: &std::path::Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while gone.exists() {
        assert!(Instant::now() < deadline, "{} stays", gone.display());
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_file_is_copied_under_its_name_and_goes_with_whoever_wanted_it() {
    let from = folder(&["a.png"]);
    let copy = FileCopy::start(at(&from, "a.png"));
    // Known from the start: the program's end deletes it even while it is copied.
    let early = copy.folder().expect("its folder at once");
    let Copied::Here(path) = settled(|| copy.look()) else {
        panic!("not copied");
    };
    assert_eq!(path.file_name().unwrap(), "a.png");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a.png");
    assert_ne!(path.parent(), Some(from.path()), "a copy of the program's");
    let place = copy.folder().expect("its folder");
    assert_eq!(path.parent(), Some(place.as_path()));
    assert_eq!(early, place);
    drop(copy);
    until_gone(&place);
    assert!(from.path().join("a.png").is_file(), "the file itself stays");
}

#[test]
fn a_file_that_is_not_there_fails() {
    let from = folder(&[]);
    let copy = FileCopy::start(at(&from, "a.png"));
    let early = copy.folder();
    assert_eq!(settled(|| copy.look()), Copied::Failed);
    assert_eq!(copy.folder(), None);
    assert!(
        early.is_some_and(|folder| !folder.exists()),
        "its folder goes"
    );
}

/// One let go while it is copied: nothing of it is left once the copying ends.
#[test]
fn one_let_go_meanwhile_leaves_nothing() {
    let from = folder(&["a.png"]);
    let copy = FileCopy::start(at(&from, "a.png"));
    let stage = Arc::clone(&copy.stage);
    let place = copy.folder();
    drop(copy);
    let deadline = Instant::now() + Duration::from_secs(10);
    // The thread's own hold of the stage ends with it.
    while Arc::strong_count(&stage) > 1 {
        assert!(Instant::now() < deadline, "the copying goes on");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        matches!(*locked(&stage), Stage::LetGo),
        "no copy told of any more"
    );
    if let Some(place) = place {
        until_gone(&place);
    }
}

#[test]
fn a_window_asks_once_and_keeps_the_last_ones() {
    let names: Vec<String> = (0..=MOST).map(|at| format!("{at}.png")).collect();
    let from = folder(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut copies = FileCopies::default();
    let first = at(&from, &names[0]);
    let Copied::Here(path) = settled(|| copies.ask(&first)) else {
        panic!("not copied");
    };
    assert_eq!(copies.ask(&first), Copied::Here(path.clone()), "the same");
    assert_eq!(copies.folders().count(), 1);
    for name in &names[1..MOST] {
        settled(|| copies.ask(&at(&from, name)));
    }
    assert_eq!(copies.ask(&first), Copied::Here(path.clone()), "still kept");
    let last = at(&from, &names[MOST]);
    settled(|| copies.ask(&last));
    assert_eq!(copies.folders().count(), MOST);
    assert!(path.is_file(), "asked for lately: kept");
    let second = settled(|| copies.ask(&at(&from, &names[1])));
    assert!(matches!(second, Copied::Here(_)), "gone, copied anew");
}

/// The copy asked for longest ago goes first, and its folder with it.
#[test]
fn the_copy_asked_for_longest_ago_goes_first() {
    let names: Vec<String> = (0..=MOST).map(|at| format!("{at}.png")).collect();
    let from = folder(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut copies = FileCopies::default();
    let mut places = Vec::new();
    for name in &names {
        let Copied::Here(path) = settled(|| copies.ask(&at(&from, name))) else {
            panic!("{name} not copied");
        };
        places.push(path.parent().unwrap().to_path_buf());
    }
    let kept: Vec<PathBuf> = copies.folders().collect();
    assert_eq!(kept, places[1..]);
    until_gone(&places[0]);
}

/// A reader that gives some bytes, then fails.
struct Broken(bool);

impl io::Read for Broken {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if std::mem::replace(&mut self.0, true) {
            return Err(io::Error::other("broken"));
        }
        buffer[..4].copy_from_slice(b"half");
        Ok(4)
    }
}

/// A copy that fails leaves nothing; one that is made has the panel's name with no path in it.
#[test]
fn a_copy_is_made_whole_or_not_at_all() {
    let temp = tempfile::tempdir().unwrap();
    let place = |name: &str| {
        let folder = temp.path().join(name);
        std::fs::create_dir(&folder).unwrap();
        folder
    };
    let failed = place("failed");
    assert!(extract_into(Box::new(Broken(false)), "a.png", failed.clone()).is_err());
    assert!(!failed.exists(), "its folder goes");
    let made = place("made");
    let reader: Box<dyn io::Read + Send> = Box::new(&b"data"[..]);
    let (folder, copy) = extract_into(reader, "sub/a.png", made.clone()).unwrap();
    assert_eq!((folder, copy.clone()), (made.clone(), made.join("a.png")));
    assert_eq!(std::fs::read(&copy).unwrap(), b"data");
}

#[test]
fn a_failed_copy_is_tried_again_when_asked_again() {
    let from = folder(&[]);
    let mut copies = FileCopies::default();
    let origin = at(&from, "late.png");
    assert_eq!(settled(|| copies.ask(&origin)), Copied::Failed);
    std::fs::write(from.path().join("late.png"), "now").unwrap();
    assert!(matches!(settled(|| copies.ask(&origin)), Copied::Here(_)));
}
