use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use nc_plugin_sdk::ErrorKind;

use super::*;
use crate::phone::{Facts, Item};
use crate::phones::Found;

/// A phone in memory that takes one file at a time, as Windows' driver does.
#[derive(Default)]
struct State {
    files: BTreeMap<String, (Vec<u8>, Option<SystemTime>)>,
    going: Option<(String, u64, Vec<u8>, Option<SystemTime>)>,
    aborted: Vec<String>,
    /// How long it takes to begin a file.
    slow: Duration,
}

#[derive(Clone, Default)]
struct Played(Arc<Mutex<State>>);

impl Played {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn data(&self, path: &str) -> Option<Vec<u8>> {
        self.state().files.get(path).map(|(data, _)| data.clone())
    }
}

impl Phone for Played {
    fn facts(&self) -> Facts {
        Facts::default()
    }
    fn list(&mut self, _: &str, _: &Stop) -> Result<Vec<Item>, Fault> {
        Ok(Vec::new())
    }
    fn stat(&mut self, path: &str, _: &Stop) -> Result<Item, Fault> {
        match self.state().files.contains_key(path) {
            true => Ok(Item::default()),
            false => Err(Fault::NotFound),
        }
    }
    fn read(&mut self, _: &str, _: u64, _: usize, _: &Stop) -> Result<Vec<u8>, Fault> {
        Err(Fault::Unsupported)
    }
    fn make(
        &mut self,
        path: &str,
        size: u64,
        modified: Option<SystemTime>,
        _: &Stop,
    ) -> Result<(), Fault> {
        let slow = self.state().slow;
        std::thread::sleep(slow);
        let mut state = self.state();
        if state.going.is_some() {
            return Err(Fault::Busy);
        }
        if state.files.contains_key(path) {
            return Err(Fault::Exists);
        }
        state.going = Some((path.to_string(), size, Vec::new(), modified));
        Ok(())
    }
    fn append(&mut self, path: &str, data: Vec<u8>) -> Result<(), Fault> {
        let mut state = self.state();
        match &mut state.going {
            Some((going, _, taken, _)) if going == path => taken.extend(data),
            _ => return Err(Fault::Gone),
        }
        Ok(())
    }
    fn finish(&mut self, path: &str) -> Result<(), Fault> {
        let mut state = self.state();
        let (_, size, data, modified) = state.going.take().ok_or(Fault::Gone)?;
        if data.len() as u64 != size {
            return Err(Fault::Changed);
        }
        state.files.insert(path.to_string(), (data, modified));
        Ok(())
    }
    fn abort(&mut self, path: &str) {
        let mut state = self.state();
        state.going = None;
        state.aborted.push(path.to_string());
    }
    fn make_folder(&mut self, _: &str, _: &Stop) -> Result<(), Fault> {
        Err(Fault::Unsupported)
    }
    fn rename(&mut self, _: &str, _: &str, _: bool, _: &Stop) -> Result<(), Fault> {
        Err(Fault::Unsupported)
    }
    fn remove(&mut self, _: &str, _: bool, _: &Stop) -> Result<(), Fault> {
        Err(Fault::Unsupported)
    }
}

fn played() -> (Phones, Played) {
    let phone = Played::default();
    let ours = phone.clone();
    let phones = Phones::new(
        move || {
            let ours = ours.clone();
            Ok(vec![Found {
                key: "a".to_string(),
                name: "Pixel".to_string(),
                serial: String::new(),
                note: String::new(),
                open: Arc::new(move || Ok(Box::new(ours.clone()))),
            }])
        },
        |_, _| Err(Fault::Held),
    );
    (phones, phone)
}

fn never() -> bool {
    false
}

fn day() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_719_835_200)
}

fn coming(size: Option<u64>, from_panel: bool) -> Coming {
    Coming {
        size,
        modified: Some(day()),
        from_panel,
    }
}

#[test]
fn a_file_of_a_known_size_goes_as_it_comes() {
    let ((mut phones, phone), mut writing) = (played(), Writing::default());
    writing.told_of("/Pixel/a", &coming(Some(6), false));
    writing.begin(&mut phones, "/Pixel/a", b"", &never).unwrap();
    assert!(writing.is_going());
    writing
        .add(&mut phones, "/Pixel/a", b"one", &never)
        .unwrap();
    let going = phone
        .state()
        .going
        .clone()
        .map(|(_, size, data, _)| (size, data));
    assert_eq!(going, Some((6, b"one".to_vec())), "on the phone at once");
    writing
        .add(&mut phones, "/Pixel/a", b"two", &never)
        .unwrap();
    writing.end(&mut phones, "/Pixel/a", &never).unwrap();
    assert!(!writing.is_going());
    let file = phone.state().files.get("/a").cloned();
    assert_eq!(file, Some((b"onetwo".to_vec(), Some(day()))));
}

/// An editor's copy told of nothing, a file written as text, a copy within the phone: sent at the end.
#[test]
fn a_file_the_phone_cannot_take_yet_waits_for_its_end() {
    let ((mut phones, phone), mut writing) = (played(), Writing::default());
    let cases = [
        ("/Pixel/untold", None),
        ("/Pixel/text", Some(coming(None, false))),
        ("/Pixel/own", Some(coming(Some(1), true))),
    ];
    for (path, told) in &cases {
        if let Some(told) = told {
            writing.told_of(path, told);
        }
        writing.begin(&mut phones, path, b"one", &never).unwrap();
    }
    // Longer than a piece.
    let long = vec![7u8; PIECE + 5];
    for (path, _) in &cases {
        writing.add(&mut phones, path, &long, &never).unwrap();
        assert_eq!(phone.data(&path[6..]), None);
    }
    for (path, told) in &cases {
        writing.end(&mut phones, path, &never).unwrap();
        let (data, modified) = phone.state().files[&path[6..]].clone();
        assert_eq!((&data[..3], data.len()), (&b"one"[..], PIECE + 8));
        assert_eq!(modified, told.map(|_| day()));
    }
}

#[test]
fn a_second_file_waits_while_the_phone_takes_the_first() {
    let ((mut phones, phone), mut writing) = (played(), Writing::default());
    for path in ["/Pixel/a", "/Pixel/b"] {
        writing.told_of(path, &coming(Some(1), false));
        writing.begin(&mut phones, path, b"", &never).unwrap();
        writing.add(&mut phones, path, b"x", &never).unwrap();
    }
    writing.end(&mut phones, "/Pixel/a", &never).unwrap();
    writing.end(&mut phones, "/Pixel/b", &never).unwrap();
    assert_eq!(phone.data("/a"), Some(b"x".to_vec()));
    assert_eq!(phone.data("/b"), Some(b"x".to_vec()));
}

#[test]
fn a_file_there_already_is_refused_before_its_data() {
    let ((mut phones, phone), mut writing) = (played(), Writing::default());
    (phone.state().files).insert("/a".to_string(), (Vec::new(), None));
    for told in [None, Some(coming(Some(1), false))] {
        if let Some(told) = told {
            writing.told_of("/Pixel/a", &told);
        }
        let refused = writing.begin(&mut phones, "/Pixel/a", b"", &never);
        assert_eq!(refused.unwrap_err().kind, ErrorKind::Exists);
        assert!(!writing.is_going());
    }
    let grown = writing.add(&mut phones, "/Pixel/a", b"x", &never);
    assert_eq!(grown.unwrap_err().kind, ErrorKind::Unsupported);
    assert!(phone.state().aborted.is_empty(), "nothing was begun");
}

/// What was told of a file holds for that one copy only: a file written there later and told of
/// nothing waits for its end, whatever size the one before had.
#[test]
fn what_was_told_of_a_file_holds_for_its_one_copy() {
    let ((mut phones, phone), mut writing) = (played(), Writing::default());
    writing.told_of("/Pixel/a", &coming(Some(3), false));
    writing
        .begin(&mut phones, "/Pixel/a", b"abc", &never)
        .unwrap();
    writing.end(&mut phones, "/Pixel/a", &never).unwrap();
    phone.state().files.clear();
    // A copy told of, then given up before it began.
    writing.told_of("/Pixel/b", &coming(Some(3), false));
    writing.drop_file(&mut phones, "/Pixel/b").unwrap();
    for path in ["/Pixel/a", "/Pixel/b"] {
        writing.begin(&mut phones, path, b"longer", &never).unwrap();
        writing.end(&mut phones, path, &never).unwrap();
        assert_eq!(phone.data(&path[6..]), Some(b"longer".to_vec()), "{path}");
    }
}

/// The date known of a file is the one it was given last, under the name it has now.
#[test]
fn the_date_known_of_a_file_is_the_one_given_last() {
    let ((mut phones, phone), mut writing) = (played(), Writing::default());
    let later = day() + Duration::from_secs(60);
    let write = |writing: &mut Writing, phones: &mut Phones, path: &str, modified| {
        let told = Coming {
            modified: Some(modified),
            ..coming(Some(0), false)
        };
        writing.told_of(path, &told);
        writing.begin(phones, path, b"", &never).unwrap();
        writing.end(phones, path, &never).unwrap();
    };
    let modified = |modified| Times {
        modified: Some(modified),
        ..Times::default()
    };
    write(&mut writing, &mut phones, "/Pixel/a", day());
    phone.state().files.clear();
    write(&mut writing, &mut phones, "/Pixel/a", later);
    assert!(writing.has_times("/Pixel/a", &modified(later)));
    assert!(!writing.has_times("/Pixel/a", &modified(day())));
    // Put in the place of one written before.
    write(&mut writing, &mut phones, "/Pixel/.b.nc-tmp", day());
    writing.renamed("/Pixel/.b.nc-tmp", "/Pixel/a");
    assert!(writing.has_times("/Pixel/a", &modified(day())));
    assert!(!writing.has_times("/Pixel/a", &modified(later)));
}

#[test]
fn a_file_given_up_leaves_nothing() {
    let ((mut phones, phone), mut writing) = (played(), Writing::default());
    writing.told_of("/Pixel/a", &coming(Some(6), false));
    writing
        .begin(&mut phones, "/Pixel/a", b"one", &never)
        .unwrap();
    writing
        .begin(&mut phones, "/Pixel/b", b"one", &never)
        .unwrap();
    writing.drop_file(&mut phones, "/Pixel/a").unwrap();
    writing.drop_file(&mut phones, "/Pixel/b").unwrap();
    writing.drop_file(&mut phones, "/Pixel/none").unwrap();
    assert!(!writing.is_going());
    assert_eq!(phone.state().aborted, ["/a"]);
    assert!(phone.state().files.is_empty() && phone.state().going.is_none());
}

/// A waiting file stopped on its way leaves nothing: the phone's thread gives it up.
#[test]
fn a_waiting_file_stopped_is_given_up() {
    let mut phone = Played::default();
    let mut scratch = Scratch::new().unwrap();
    scratch.add(b"data").unwrap();
    let stop = Stop::default();
    stop.set();
    let sent = send(&mut phone, "/a", &mut scratch, None, &stop);
    assert_eq!(sent, Err(Fault::Cancelled));
    assert_eq!(phone.state().aborted, ["/a"]);
}

/// Esc just as the phone begins a file: it is told to give it up, or it would wait for it forever.
#[test]
fn a_file_left_at_esc_as_it_begins_is_given_up() {
    let ((mut phones, phone), mut writing) = (played(), Writing::default());
    phone.state().slow = Duration::from_millis(300);
    writing.told_of("/Pixel/a", &coming(Some(6), false));
    let left = writing.begin(&mut phones, "/Pixel/a", b"", &|| true);
    assert_eq!(left.unwrap_err().kind, ErrorKind::Cancelled);
    assert!(!writing.is_going());
    assert!(phone.state().going.is_none());
    assert_eq!(phone.state().aborted, ["/a"]);
}

/// A phone that holds a call longer than it is waited for is told to give the file up all the same.
#[test]
fn a_file_given_up_by_a_phone_slow_to_answer_is_let_go_of() {
    let ((mut phones, phone), mut writing) = (played(), Writing::default());
    writing.told_of("/Pixel/a", &coming(Some(6), false));
    writing.begin(&mut phones, "/Pixel/a", b"", &never).unwrap();
    let (go, held) = std::sync::mpsc::channel::<()>();
    let stuck = phones.ask("/Pixel/x", &|| true, move |_, _, _| {
        let _ = held.recv_timeout(Duration::from_secs(30));
        Ok(())
    });
    assert_eq!(stuck.unwrap_err().kind, ErrorKind::Cancelled);
    let given_up = std::thread::spawn(move || {
        std::thread::sleep(PATIENCE + Duration::from_millis(500));
        go.send(())
    });
    assert!(
        writing.drop_file(&mut phones, "/Pixel/a").is_err(),
        "not waited for longer"
    );
    given_up.join().unwrap().unwrap();
    let since = Instant::now();
    while phone.state().aborted.is_empty() && since.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(phone.state().aborted, ["/a"]);
    assert!(phone.state().going.is_none());
}

#[test]
fn a_date_given_as_the_file_was_made_is_kept_under_its_new_name() {
    let ((mut phones, _), mut writing) = (played(), Writing::default());
    writing.told_of("/Pixel/.a.nc-tmp", &coming(Some(0), false));
    writing
        .begin(&mut phones, "/Pixel/.a.nc-tmp", b"", &never)
        .unwrap();
    writing
        .end(&mut phones, "/Pixel/.a.nc-tmp", &never)
        .unwrap();
    writing.renamed("/Pixel/.a.nc-tmp", "/Pixel/a");
    let modified = |modified| Times {
        modified,
        ..Times::default()
    };
    let half = Duration::from_millis(500);
    assert!(writing.has_times("/Pixel/a", &modified(Some(day() + half))));
    assert!(!writing.has_times("/Pixel/.a.nc-tmp", &modified(Some(day()))));
    assert!(!writing.has_times("/Pixel/a", &modified(Some(day() + Duration::from_secs(2)))));
    assert!(writing.has_times("/Pixel/other", &modified(None)));
    let created = Times {
        created: Some(day()),
        ..modified(Some(day()))
    };
    assert!(!writing.has_times("/Pixel/a", &created));
}
