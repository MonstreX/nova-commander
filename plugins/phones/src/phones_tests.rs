use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use nc_plugin_sdk::ErrorKind;

use super::*;

/// A phone with one storage, whose one file's name is the phone's key; a read loses the connection.
struct Played(String);

impl Phone for Played {
    fn facts(&self) -> Facts {
        Facts {
            model: self.0.clone(),
            ..Facts::default()
        }
    }
    fn list(&mut self, path: &str, _stop: &Stop) -> Result<Vec<Item>, Fault> {
        Ok(vec![match path {
            "/" => Item::folder("Internal"),
            _ => Item {
                name: self.0.clone(),
                ..Item::default()
            },
        }])
    }
    fn stat(&mut self, _path: &str, _stop: &Stop) -> Result<Item, Fault> {
        Err(Fault::NotFound)
    }
    fn read(&mut self, _: &str, _: u64, _: usize, _: &Stop) -> Result<Vec<u8>, Fault> {
        Err(Fault::Gone)
    }
    crate::phone::read_only!();
}

type Plugged = Rc<RefCell<Vec<(&'static str, &'static str)>>>;

/// The phones plugged in (the key, the name), how many connections were opened.
fn played(plugged: &[(&'static str, &'static str)]) -> (Phones, Plugged, Arc<AtomicUsize>) {
    let plugged: Plugged = Rc::new(RefCell::new(plugged.to_vec()));
    let opened = Arc::new(AtomicUsize::new(0));
    let (seen, count) = (Rc::clone(&plugged), Arc::clone(&opened));
    let phones = Phones::new(
        move || {
            let found = |(key, name): &(&'static str, &'static str)| {
                let (key, count) = (key.to_string(), Arc::clone(&count));
                Found {
                    key: key.clone(),
                    name: name.to_string(),
                    // `a@2`: the phone `a` in another socket; `adb:a`: the phone `a` by ADB.
                    serial: (key.rsplit(':').next().unwrap_or_default())
                        .split('@')
                        .next()
                        .unwrap_or_default()
                        .to_string(),
                    note: "played".to_string(),
                    open: Arc::new(move || {
                        count.fetch_add(1, Ordering::SeqCst);
                        Ok(Box::new(Played(key.clone())))
                    }),
                }
            };
            Ok(seen.borrow().iter().map(found).collect())
        },
        |_, _| Err(Fault::Held),
    );
    (phones, plugged, opened)
}

fn never() -> bool {
    false
}

fn shown(phones: &mut Phones) -> Vec<String> {
    let found = phones.look().unwrap().iter();
    found.map(|found| found.name.clone()).collect()
}

fn listed(phones: &mut Phones, path: &str) -> Vec<String> {
    let items = phones.list(path, &never).unwrap();
    items.into_iter().map(|item| item.name).collect()
}

#[test]
fn phones_of_one_name_are_told_apart_in_one_order() {
    let (mut phones, plugged, _) = played(&[("b", "Pixel"), ("a", "Pixel"), ("c", "Galaxy")]);
    assert_eq!(shown(&mut phones), ["Galaxy", "Pixel", "Pixel (2)"]);
    assert_eq!(listed(&mut phones, "/Pixel/Internal"), ["a"]);
    assert_eq!(listed(&mut phones, "/Pixel (2)/Internal"), ["b"]);
    plugged.borrow_mut().reverse();
    shown(&mut phones);
    assert_eq!(listed(&mut phones, "/Pixel/Internal"), ["a"]);
}

/// A name stays its phone's: what goes on at `/Pixel` never goes on with another phone of that model.
#[test]
fn a_phones_name_is_never_another_ones() {
    let (mut phones, plugged, _) = played(&[("b", "Pixel"), ("a", "Pixel")]);
    assert_eq!(shown(&mut phones), ["Pixel", "Pixel (2)"]);
    *plugged.borrow_mut() = vec![("b", "Pixel"), ("0", "Pixel")];
    assert_eq!(shown(&mut phones), ["Pixel (3)", "Pixel (2)"]);
    let missed = phones.list("/Pixel", &never).unwrap_err();
    assert_eq!(missed.kind, ErrorKind::NotFound);
    assert_eq!(listed(&mut phones, "/Pixel (2)/Internal"), ["b"]);
    *plugged.borrow_mut() = vec![("a@4", "Pixel"), ("b", "Pixel")];
    assert_eq!(
        shown(&mut phones),
        ["Pixel", "Pixel (2)"],
        "in another socket"
    );
    phones.let_go();
    *plugged.borrow_mut() = vec![("b", "Pixel")];
    assert_eq!(shown(&mut phones), ["Pixel"], "named anew once let go");
}

#[test]
fn one_phone_by_two_ways_is_known_for_one() {
    let (mut phones, _, _) = played(&[
        ("mtp:1:a", "Pixel"),
        ("adb:a", "Pixel (ADB)"),
        ("z", "Pixel"),
    ]);
    assert_eq!(shown(&mut phones), ["Pixel", "Pixel (2)", "Pixel (ADB)"]);
    assert!(phones.one_device("/Pixel/Internal/a", "/Pixel (ADB)/File system/a"));
    assert!(!phones.one_device("/Pixel/Internal/a", "/Pixel (2)/Internal/a"));
    assert!(!phones.one_device("/Pixel/Internal/a", "/None/a"));
}

/// Looked for again and again, each phone keeps its name: the one reached by ADB too, and those whose
/// serial number is not known. Two of no serial number are never taken for one device.
#[test]
fn names_stay_with_their_phones_look_after_look() {
    let (mut phones, _, _) = played(&[
        ("mtp:1:a", "Pixel"),
        ("adb:a", "Pixel (ADB)"),
        ("mtp:2:", "Galaxy"),
        ("mtp:3:", "Galaxy"),
    ]);
    for _ in 0..3 {
        let shown = shown(&mut phones);
        assert_eq!(shown, ["Galaxy", "Galaxy (2)", "Pixel", "Pixel (ADB)"]);
        assert_eq!(listed(&mut phones, "/Pixel/Internal"), ["mtp:1:a"]);
        let by_adb = listed(&mut phones, "/Pixel (ADB)/Internal");
        assert_eq!(by_adb, ["adb:a"]);
        assert_eq!(listed(&mut phones, "/Galaxy/Internal"), ["mtp:2:"]);
        assert_eq!(listed(&mut phones, "/Galaxy (2)/Internal"), ["mtp:3:"]);
    }
    assert!(!phones.one_device("/Galaxy/Internal/a", "/Galaxy (2)/Internal/a"));
    assert!(!phones.one_device("/Galaxy/a", "/Galaxy/a"), "not known");
    assert!(phones.one_device("/Pixel (ADB)/a", "/Pixel/b"));
}

/// Two phones that tell one serial number (cheap ones often do) are two phones of two names.
#[test]
fn phones_of_one_serial_number_are_told_apart() {
    let (mut phones, _, _) = played(&[("mtp:1:S", "Pixel"), ("mtp:2:S", "Pixel")]);
    // Look after look: they would else change their names each time.
    for _ in 0..3 {
        assert_eq!(shown(&mut phones), ["Pixel", "Pixel (2)"]);
        assert_eq!(listed(&mut phones, "/Pixel/Internal"), ["mtp:1:S"]);
        assert_eq!(listed(&mut phones, "/Pixel (2)/Internal"), ["mtp:2:S"]);
    }
}

/// A phone another program took while its connection was being made anew is made free the next time.
#[test]
fn a_phone_taken_by_another_program_meanwhile_is_made_free() {
    let opened = Arc::new(AtomicUsize::new(0));
    let freed = Rc::new(RefCell::new(0));
    let (count, frees) = (Arc::clone(&opened), Rc::clone(&freed));
    let mut phones = Phones::new(
        move || {
            let count = Arc::clone(&count);
            Ok(vec![Found {
                key: "a".to_string(),
                name: "Pixel".to_string(),
                serial: "R58M".to_string(),
                note: "played".to_string(),
                open: Arc::new(move || match count.fetch_add(1, Ordering::SeqCst) {
                    1 | 2 => Err(Fault::Held),
                    _ => Ok(Box::new(Played("a".to_string()))),
                }),
            }])
        },
        move |_, _| {
            *frees.borrow_mut() += 1;
            Ok(())
        },
    );
    assert_eq!(listed(&mut phones, "/Pixel"), ["Internal"]);
    let lost = phones.ask("/Pixel/Internal/a", &never, |phone, path, stop| {
        phone.read(path, 0, 1, stop)
    });
    assert_eq!(lost.unwrap_err().kind, ErrorKind::Other);
    assert!(phones.list("/Pixel", &never).is_err(), "taken meanwhile");
    assert_eq!(*freed.borrow(), 0);
    assert_eq!(listed(&mut phones, "/Pixel"), ["Internal"]);
    assert_eq!(*freed.borrow(), 1, "asked to let it go");
}

/// A call left to a phone is done when the phone comes to it, though it is no more waited for.
#[test]
fn a_call_left_to_a_phone_is_done_though_not_waited_for() {
    let (mut phones, _, _) = played(&[("a", "Pixel")]);
    let (go, held) = std::sync::mpsc::channel::<()>();
    let stuck = phones.ask("/Pixel/x", &|| true, move |_, _, _| {
        let _ = held.recv_timeout(std::time::Duration::from_secs(30));
        Ok(())
    });
    assert_eq!(stuck.unwrap_err().kind, ErrorKind::Cancelled);
    let (told, seen) = std::sync::mpsc::channel();
    let left = phones.leave("/Pixel/Internal/a", &|| true, move |_, path, stop| {
        let _ = told.send((path.to_string(), stop.check()));
        Ok(())
    });
    assert_eq!(left.unwrap_err().kind, ErrorKind::Cancelled);
    go.send(()).unwrap();
    let done = seen.recv_timeout(std::time::Duration::from_secs(30));
    assert_eq!(done, Ok(("/Internal/a".to_string(), Ok(()))));
}

#[test]
fn a_phone_is_found_by_a_path_never_listed_and_missed_once_unplugged() {
    let (mut phones, plugged, opened) = played(&[("a", "Pixel")]);
    assert_eq!(listed(&mut phones, "/Pixel/Internal"), ["a"]);
    assert_eq!(listed(&mut phones, "/Pixel"), ["Internal"]);
    assert_eq!(opened.load(Ordering::SeqCst), 1, "one connection for all");
    plugged.borrow_mut().clear();
    assert!(shown(&mut phones).is_empty());
    let missed = phones.list("/Pixel", &never).unwrap_err();
    assert_eq!(missed.kind, ErrorKind::NotFound);
    assert!(missed.message.contains("Pixel"), "{}", missed.message);
    plugged.borrow_mut().push(("a", "Pixel"));
    assert_eq!(listed(&mut phones, "/Pixel"), ["Internal"]);
    assert_eq!(opened.load(Ordering::SeqCst), 2);
}

/// A connection lost is told of by the file, and the phone is looked for again: it may be in another
/// socket by then.
#[test]
fn a_phone_lost_is_looked_for_again() {
    let (mut phones, plugged, _) = played(&[("a", "Pixel")]);
    let read = |phones: &mut Phones, path: &str| {
        phones.ask(path, &never, |phone, path, stop| {
            phone.read(path, 0, 1, stop)
        })
    };
    let lost = read(&mut phones, "/Pixel/Internal/a").unwrap_err();
    assert_eq!(lost.kind, ErrorKind::Other);
    *plugged.borrow_mut() = vec![("a@2", "Pixel")];
    assert_eq!(listed(&mut phones, "/Pixel/Internal"), ["a@2"]);
    let top = phones.ask("/", &never, |_, _, _| Ok(())).unwrap_err();
    assert_eq!(top.kind, ErrorKind::Unsupported);
}

#[test]
fn what_a_phone_told_of_itself_is_kept_until_it_is_let_go() {
    let (mut phones, _, _) = played(&[("a", "Pixel")]);
    assert!(phones.told("/Pixel").is_none());
    listed(&mut phones, "/Pixel");
    let (found, told) = phones.told("/Pixel/Internal/DCIM").unwrap();
    assert_eq!(found.note, "played");
    assert_eq!(told.facts.model, "a");
    assert_eq!(told.storages, [Item::folder("Internal")]);
    listed(&mut phones, "/Pixel/Internal");
    let storages = &phones.told("/Pixel").unwrap().1.storages;
    assert_eq!(
        storages,
        &[Item::folder("Internal")],
        "not a folder's items"
    );
    phones.let_go();
    assert!(phones.told("/Pixel").is_none());
    assert_eq!(listed(&mut phones, "/Pixel"), ["Internal"]);
}

/// A phone the desktop holds is asked about once, then opened as soon as it is free; refused, it is asked
/// about again the next time.
#[test]
fn a_phone_held_is_made_free_first() {
    let held = Arc::new(AtomicUsize::new(usize::MAX));
    let asked = Rc::new(RefCell::new(Vec::new()));
    let (seen, left) = (Arc::clone(&held), Arc::clone(&held));
    let questions = Rc::clone(&asked);
    let mut phones = Phones::new(
        move || {
            let seen = Arc::clone(&seen);
            Ok(vec![Found {
                key: "a".to_string(),
                name: "Pixel".to_string(),
                serial: "R58M".to_string(),
                note: "played".to_string(),
                open: Arc::new(move || match seen.load(Ordering::SeqCst) {
                    0 => Ok(Box::new(Played("a".to_string()))),
                    times => {
                        seen.store(times - 1, Ordering::SeqCst);
                        Err(Fault::Held)
                    }
                }),
            }])
        },
        move |found, _| {
            questions.borrow_mut().push(found.serial.clone());
            match questions.borrow().len() {
                1 => Err(Fault::Cancelled),
                2 => Err(Fault::HeldBy("digikam".to_string())),
                _ => {
                    // Free a moment after.
                    left.store(2, Ordering::SeqCst);
                    Ok(())
                }
            }
        },
    );
    let refused = phones.list("/Pixel", &never).unwrap_err();
    assert_eq!(refused.kind, ErrorKind::Cancelled);
    let told = phones.list("/Pixel", &never).unwrap_err();
    assert!(told.message.contains("digikam"), "{}", told.message);
    assert_eq!(listed(&mut phones, "/Pixel"), ["Internal"]);
    assert_eq!(listed(&mut phones, "/Pixel/Internal"), ["a"]);
    assert_eq!(*asked.borrow(), ["R58M", "R58M", "R58M"]);
}

/// A phone whose storage `Internal` has the free space `room` says, its storages' listings counted,
/// failing while `failing` holds.
struct Roomy {
    room: Arc<AtomicUsize>,
    storages_listed: Arc<AtomicUsize>,
    failing: Arc<AtomicBool>,
}

impl Phone for Roomy {
    fn facts(&self) -> Facts {
        Facts::default()
    }
    fn list(&mut self, path: &str, _stop: &Stop) -> Result<Vec<Item>, Fault> {
        if path != "/" {
            return Ok(vec![Item::folder("DCIM")]);
        }
        self.storages_listed.fetch_add(1, Ordering::SeqCst);
        if self.failing.load(Ordering::SeqCst) {
            return Err(Fault::Busy);
        }
        let free = u64::try_from(self.room.load(Ordering::SeqCst)).unwrap();
        Ok(vec![Item {
            free: Some(free),
            ..Item::folder("Internal")
        }])
    }
    fn stat(&mut self, _path: &str, _stop: &Stop) -> Result<Item, Fault> {
        Err(Fault::NotFound)
    }
    fn read(&mut self, _: &str, _: u64, _: usize, _: &Stop) -> Result<Vec<u8>, Fault> {
        Err(Fault::Unsupported)
    }
    crate::phone::read_only!();
}

/// The phones `Pixel` and `Galaxy`, each a [`Roomy`] of its own room; the storages' listings of both
/// counted, failing while `failing` holds.
fn roomy(
    pixel: &Arc<AtomicUsize>,
    galaxy: &Arc<AtomicUsize>,
    count: &Arc<AtomicUsize>,
    failing: &Arc<AtomicBool>,
) -> Phones {
    let phones = [
        ("a", "Pixel", Arc::clone(pixel)),
        ("b", "Galaxy", Arc::clone(galaxy)),
    ];
    let (count, failing) = (Arc::clone(count), Arc::clone(failing));
    Phones::new(
        move || {
            let found = |(key, name, room): &(&str, &str, Arc<AtomicUsize>)| {
                let (room, count, failing) =
                    (Arc::clone(room), Arc::clone(&count), Arc::clone(&failing));
                Found {
                    key: key.to_string(),
                    name: name.to_string(),
                    serial: String::new(),
                    note: "played".to_string(),
                    open: Arc::new(move || {
                        Ok(Box::new(Roomy {
                            room: Arc::clone(&room),
                            storages_listed: Arc::clone(&count),
                            failing: Arc::clone(&failing),
                        }))
                    }),
                }
            };
            Ok(phones.iter().map(found).collect())
        },
        |_, _| Err(Fault::Held),
    )
}

#[test]
fn a_storages_free_space_is_told_inside_it_and_asked_anew_once_a_file_went() {
    let (pixel, galaxy) = (
        Arc::new(AtomicUsize::new(1_000)),
        Arc::new(AtomicUsize::new(9_000)),
    );
    let storages_listed = Arc::new(AtomicUsize::new(0));
    let failing = Arc::new(AtomicBool::new(false));
    let mut phones = roomy(&pixel, &galaxy, &storages_listed, &failing);
    shown(&mut phones);
    let count = || storages_listed.load(Ordering::SeqCst);
    assert_eq!(listed(&mut phones, "/Pixel/Internal"), ["DCIM"]);
    assert_eq!(count(), 1, "the storages not known yet: listed too");
    assert_eq!(phones.free_space("/Pixel/Internal/DCIM"), Some(1_000));
    assert_eq!(phones.free_space("/Pixel/Internal"), Some(1_000));
    pixel.store(400, Ordering::SeqCst);
    listed(&mut phones, "/Pixel/Internal/DCIM");
    assert_eq!(count(), 1, "nothing changed through the panel: not asked");
    assert_eq!(phones.free_space("/Pixel/Internal"), Some(1_000));
    phones.room_changed("/Pixel/Internal/DCIM/new.jpg");
    listed(&mut phones, "/Pixel/Internal/DCIM");
    assert_eq!(count(), 2, "a file went: asked anew");
    assert_eq!(phones.free_space("/Pixel/Internal/DCIM"), Some(400));
    listed(&mut phones, "/Pixel/Internal");
    assert_eq!(count(), 2, "once");
    for above in ["/Pixel", "/", "/Pixel/Card", "/Other/Internal"] {
        assert_eq!(phones.free_space(above), None, "{above}: none");
    }
}

/// The review of U18p: a file going to one phone leaves the other's storages as they were told, and a
/// change its next listing could not ask about is asked about with the one after.
#[test]
fn a_change_is_its_phones_own_and_waits_out_a_failed_asking() {
    let (pixel, galaxy) = (
        Arc::new(AtomicUsize::new(1_000)),
        Arc::new(AtomicUsize::new(9_000)),
    );
    let storages_listed = Arc::new(AtomicUsize::new(0));
    let failing = Arc::new(AtomicBool::new(false));
    let mut phones = roomy(&pixel, &galaxy, &storages_listed, &failing);
    shown(&mut phones);
    let count = || storages_listed.load(Ordering::SeqCst);
    listed(&mut phones, "/Pixel/Internal");
    listed(&mut phones, "/Galaxy/Internal");
    assert_eq!(count(), 2, "each phone's storages once");
    galaxy.store(8_000, Ordering::SeqCst);
    phones.room_changed("/Galaxy/Internal/new.jpg");
    listed(&mut phones, "/Pixel/Internal/DCIM");
    assert_eq!(count(), 2, "the other phone's listing asks nothing");
    assert_eq!(phones.free_space("/Galaxy/Internal"), Some(9_000));
    failing.store(true, Ordering::SeqCst);
    listed(&mut phones, "/Galaxy/Internal/DCIM");
    assert_eq!(count(), 3, "asked, and failing");
    assert_eq!(
        phones.free_space("/Galaxy/Internal"),
        Some(9_000),
        "as told before"
    );
    failing.store(false, Ordering::SeqCst);
    listed(&mut phones, "/Galaxy/Internal/DCIM");
    assert_eq!(count(), 4, "the change still waits: asked again");
    assert_eq!(phones.free_space("/Galaxy/Internal"), Some(8_000));
    assert_eq!(phones.free_space("/Pixel/Internal"), Some(1_000));
    listed(&mut phones, "/Galaxy/Internal/DCIM");
    assert_eq!(count(), 4, "done with");
}
