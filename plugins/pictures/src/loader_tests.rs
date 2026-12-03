use image::{Rgba, RgbaImage};

use super::*;

#[test]
fn a_picture_is_decoded_on_its_thread() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    RgbaImage::from_pixel(5, 4, Rgba([1, 2, 3, 255]))
        .save(&path)
        .unwrap();
    let mut state = State::start(path, 0);
    assert!(state.picture().is_none());
    state.wait();
    let picture = state.picture().unwrap();
    assert_eq!((picture.width(), picture.height()), (5, 4));
    assert!(!state.poll());
}

#[test]
fn a_file_that_is_no_picture_fails() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    std::fs::write(&path, b"\x89PNG\r\n\x1a\nbroken").unwrap();
    let mut state = State::start(path, 0);
    state.wait();
    assert!(matches!(state, State::Failed(_)));
    assert!(state.picture().is_none());
    let mut missing = State::start(dir.path().join("none.png"), 0);
    missing.wait();
    assert!(matches!(missing, State::Failed(_)));
}

#[test]
fn a_decode_given_up_is_no_longer_wanted() {
    let dir = tempfile::tempdir().unwrap();
    let state = State::start(dir.path().join("none.png"), 0);
    let State::Loading(pending, _) = &state else {
        panic!("not loading");
    };
    let wanted = Arc::clone(&pending.wanted);
    assert!(wanted.load(Ordering::Relaxed));
    drop(state);
    assert!(!wanted.load(Ordering::Relaxed), "the next picture asked");
}

/// A picture of 3 x 2 pixels saved in `dir`.
fn small_png(dir: &std::path::Path) -> PathBuf {
    let path = dir.join("small.png");
    RgbaImage::from_pixel(3, 2, Rgba([9, 8, 7, 255]))
        .save(&path)
        .unwrap();
    path
}

/// The tests that hold every turn, one at a time (two holding one turn each would wait for good).
static HOLDING: Mutex<()> = Mutex::new(());

fn holding() -> std::sync::MutexGuard<'static, ()> {
    HOLDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Review I7: while [`DECODERS`] decodes run no other starts; one ending lets the next go.
#[test]
fn at_most_two_decode_at_once() {
    assert_eq!(DECODERS, 2);
    let _alone = holding();
    // Every turn held here: no decoder of any test runs until they are given back.
    let first = Turn::take();
    let second = Turn::take();
    let (started, heard) = std::sync::mpsc::channel();
    let third = std::thread::spawn(move || {
        let turn = Turn::take();
        started.send(()).unwrap();
        drop(turn);
    });
    assert_eq!(
        heard.recv_timeout(std::time::Duration::from_millis(200)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout),
        "a third waits while two run"
    );
    drop(first);
    heard
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("one ended: the third goes");
    third.join().unwrap();
    drop(second);
}

/// Review I7: a decode whose turn comes after it is no longer wanted is not done (its result never
/// sent), while one still wanted is.
#[test]
fn a_decode_no_longer_wanted_when_its_turn_comes_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let path = small_png(dir.path());
    let _alone = holding();
    let first = Turn::take();
    let second = Turn::take();
    let mut skipped = State::start(path.clone(), 0);
    let mut kept = State::start(path, 0);
    let State::Loading(pending, _) = &skipped else {
        panic!("not loading");
    };
    pending.wanted.store(false, Ordering::Relaxed);
    assert!(!skipped.poll(), "nothing decoded while the turns are held");
    drop(first);
    drop(second);
    skipped.wait();
    assert!(
        matches!(&skipped, State::Failed(error) if error == "The decoder failed"),
        "its result never sent: {skipped:?}"
    );
    kept.wait();
    let picture = kept.picture().expect("the wanted one decoded");
    assert_eq!((picture.width(), picture.height()), (3, 2));
}
