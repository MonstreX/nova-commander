use std::cell::{Cell, RefCell};
use std::fs::{self, OpenOptions};

use nc_plugin_sdk::system::registry::{Root, View, kinds};

use super::*;
use crate::store::tests::{Own, STORE};
use crate::{data, regfile};

/// A user of the tests': presses `button` at every question; "as administrator" keeps the file handed
/// and answers `code`, with 0 the changes done by the test's own rights where they reach - nothing is ever
/// run as administrator by a test.
pub struct Fake {
    /// Done at each question, as by another program while it stands.
    pub meanwhile: RefCell<Option<Box<dyn Fn()>>>,
    /// Esc at this step of the work, counted down; stays pressed.
    pub steps: Cell<u64>,
    /// `reg.exe` ends well and has done nothing.
    pub idle: bool,
    pub button: Cell<Option<usize>>,
    pub asked: RefCell<Vec<String>>,
    pub handed: RefCell<Vec<String>>,
    pub code: u32,
}

impl Fake {
    pub fn pressing(button: Option<usize>) -> Self {
        Self {
            meanwhile: RefCell::default(),
            steps: Cell::new(u64::MAX),
            idle: false,
            button: Cell::new(button),
            asked: RefCell::default(),
            handed: RefCell::default(),
            code: 0,
        }
    }
}

impl User for Fake {
    fn ask(&self, lines: &[String], _buttons: &[&str]) -> Option<usize> {
        self.asked.borrow_mut().push(lines.join("\n"));
        if let Some(meanwhile) = &*self.meanwhile.borrow() {
            meanwhile();
        }
        self.button.get()
    }

    fn stopped(&self, _done: u64, _item: &str) -> bool {
        self.steps.set(self.steps.get().saturating_sub(1));
        self.steps.get() == 0
    }

    fn as_admin(&self, arguments: &str) -> io::Result<u32> {
        let path = arguments.split('"').nth(1).unwrap();
        // Held: read by anyone, changed by none.
        assert!(OpenOptions::new().write(true).open(path).is_err());
        assert!(fs::remove_file(path).is_err());
        let sections = regfile::parse(&fs::read(path).unwrap()).unwrap();
        let mut handed = self.handed.borrow_mut();
        handed.push(format!(
            "{} {sections:?}",
            arguments.rsplit(' ').next().unwrap()
        ));
        if self.code == 0 && !self.idle {
            let _ = STORE.apply(&sections, &mut |_| false);
        }
        Ok(self.code)
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

fn text(text: &str) -> Content {
    (kinds::SZ, data::text_bytes(text))
}

#[test]
fn entries_are_deleted_once_agreed() {
    let own = Own::new("work-delete");
    own.set("key", "x", kinds::SZ, &[]);
    own.set("", "value", kinds::SZ, &[]);
    own.set("", "stays", kinds::SZ, &[]);
    let no = Fake::pressing(Some(1));
    let refused = Work::new(STORE, &no).delete(&own.0, &names(&["key", "value"]), false);
    assert_eq!(refused.unwrap_err().kind, ErrorKind::Cancelled);
    assert_eq!(own.names(), ["key", "stays", "value"]);
    assert!(no.asked.borrow()[0].contains("1 keys"), "{:?}", no.asked);
    let yes = Fake::pressing(Some(0));
    let work = Work::new(STORE, &yes);
    work.delete(&own.0, &names(&["key", "value"]), false)
        .unwrap();
    assert_eq!(own.names(), ["stays"]);
    let missing = work.delete(&own.0, &names(&["none"]), false);
    assert_eq!(missing.unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(yes.asked.borrow().len(), 1, "nothing asked of nothing");
}

#[test]
fn the_question_tells_a_key_from_a_value() {
    let question = |target: Target| delete_question(&names(&["x"]), &[target]).join("\n");
    assert!(question(Target::Key("x".into())).contains("all its subkeys"));
    assert!(question(Target::Value("x".into())).starts_with("Delete the value?"));
    let many: Vec<String> = (0..8).map(|number| format!("v{number}")).collect();
    let targets: Vec<Target> = many.iter().cloned().map(Target::Value).collect();
    let lines = delete_question(&many, &targets);
    assert_eq!(lines.len(), 1 + 5 + 1);
    assert_eq!(lines[6], "... and 3 more");
}

#[test]
fn a_question_counts_the_keys_and_the_values_it_deletes() {
    let all = names(&["k1", "v", "k2"]);
    let targets = [
        Target::Key("k1".into()),
        Target::Value("v".into()),
        Target::Key("k2".into()),
    ];
    let lines = delete_question(&all, &targets);
    assert_eq!(lines[0], "Delete 2 keys (with all in them) and 1 values?");
    assert_eq!(lines[1..], all);
}

/// Five names are all listed; the sixth is counted.
#[test]
fn a_list_names_five_and_counts_the_rest() {
    let many: Vec<String> = (0..6).map(|number| format!("n{number}")).collect();
    assert_eq!(listed(&many[..5]), many[..5]);
    let lines = listed(&many);
    assert_eq!(lines.len(), 6);
    assert_eq!(lines[5], "... and 1 more");
    assert!(listed(&[]).is_empty());
}

/// The keys go whole, the values in one change of their key, after the keys; no values, no such change.
#[test]
fn a_deletion_is_the_keys_then_the_values() {
    let place = Place::new(Root::CurrentUser, r"Software\x");
    let targets = [
        Target::Key("a".into()),
        Target::Value("v".into()),
        Target::Key("b".into()),
        Target::Value("w".into()),
    ];
    let expected = vec![
        Section::deleted(place.join("a")),
        Section::deleted(place.join("b")),
        Section::key(place.clone())
            .value("v", None)
            .value("w", None),
    ];
    assert_eq!(deletion(&place, &targets), expected);
    let keys = deletion(&place, &[Target::Key("a".into())]);
    assert_eq!(keys, [Section::deleted(place.join("a"))]);
    assert!(deletion(&place, &[]).is_empty());
}

/// A user who keeps the counts the work tells.
struct Counting(RefCell<Vec<(u64, String)>>);

impl User for Counting {
    fn ask(&self, _lines: &[String], _buttons: &[&str]) -> Option<usize> {
        None
    }

    fn stopped(&self, done: u64, item: &str) -> bool {
        self.0.borrow_mut().push((done, item.to_string()));
        false
    }

    fn as_admin(&self, _arguments: &str) -> io::Result<u32> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[test]
fn the_progress_counts_each_key_from_one() {
    let user = Counting(RefCell::default());
    let mut stop = Work::new(STORE, &user).stop();
    assert!(!stop("a") && !stop("b"));
    let told = user.0.borrow();
    assert_eq!(*told, [(1, "a".to_string()), (2, "b".to_string())]);
}

#[test]
fn a_key_is_made_by_a_name_that_can_be_one() {
    let own = Own::new("work-make");
    let user = Fake::pressing(None);
    let work = Work::new(STORE, &user);
    work.make_key(&own.0, r"a\b").unwrap();
    assert!(STORE.has_key(&own.0.join(r"a\b")));
    let again = work.make_key(&own.0, "A").unwrap_err();
    assert_eq!(again.kind, ErrorKind::Exists);
    assert!(work.make_key(&own.0, "").is_err());
    assert!(work.make_key(&own.0, r"x\\y").is_err());
    assert_eq!(own.names(), ["a"]);
}

#[test]
fn a_value_is_renamed_never_over_another() {
    let own = Own::new("work-rename");
    own.set("", "a", kinds::DWORD, &[1, 0, 0, 0]);
    own.set("", "b", kinds::SZ, &data::text_bytes("b"));
    let user = Fake::pressing(None);
    let work = Work::new(STORE, &user);
    let taken = work.rename(&own.0, "a", "B").unwrap_err();
    assert_eq!(taken.kind, ErrorKind::Exists);
    work.rename(&own.0, "a", "c").unwrap();
    assert_eq!(own.names(), ["b", "c"]);
    let value = STORE.value(&own.0, "c").unwrap().unwrap();
    assert_eq!((value.kind, value.data), (kinds::DWORD, vec![1, 0, 0, 0]));
    work.rename(&own.0, "c", "C").unwrap();
    assert_eq!(
        own.names(),
        ["C", "b"],
        "its case alone, the value still there"
    );
    // The default value gets a name.
    own.set("", "", kinds::SZ, &data::text_bytes("d"));
    work.rename(&own.0, "(Default)", "named").unwrap();
    assert_eq!(own.names(), ["C", "b", "named"]);
}

#[test]
fn a_key_is_renamed_never_over_another() {
    let own = Own::new("work-rename-key");
    own.set("a", "x", kinds::SZ, &[]);
    own.set("b", "y", kinds::SZ, &[]);
    let user = Fake::pressing(None);
    let work = Work::new(STORE, &user);
    let taken = work.rename(&own.0, "a", "B").unwrap_err();
    assert_eq!(taken.kind, ErrorKind::Exists);
    assert!(work.rename(&own.0, "a", r"x\y").is_err());
    work.rename(&own.0, "a", "c").unwrap();
    assert_eq!(own.names(), ["b", "c"]);
    assert!(user.asked.borrow().is_empty());
}

#[test]
fn entries_are_copied_and_moved_between_keys() {
    let own = Own::new("work-copy");
    own.set(r"from\key\deep", "x", kinds::BINARY, &[1]);
    own.set("from", "value", kinds::SZ, &data::text_bytes("new"));
    own.set("to", "value", kinds::SZ, &data::text_bytes("old"));
    let (from, to) = (own.0.join("from"), own.0.join("to"));
    let both = names(&["key", "value"]);
    let no = Fake::pressing(None);
    let refused = Work::new(STORE, &no).copy(&from, &both, (STORE, &to), false);
    assert_eq!(refused.unwrap_err().kind, ErrorKind::Cancelled);
    assert!(!STORE.has_key(&to.join("key")), "nothing before the answer");
    assert_eq!(*no.asked.borrow(), ["Already there:\nvalue"]);
    let yes = Fake::pressing(Some(0));
    let work = Work::new(STORE, &yes);
    work.copy(&from, &both, (STORE, &to), false).unwrap();
    let copied = STORE.value(&to, "value").unwrap().unwrap();
    assert_eq!(copied.data, data::text_bytes("new"));
    assert!(STORE.has_key(&to.join(r"key\deep")) && STORE.has_key(&from.join("key")));
    work.copy(&from, &both, (STORE, &to), true).unwrap();
    assert!(STORE.list(&from).unwrap().is_empty());
    assert!(STORE.has_key(&to.join(r"key\deep")));
}

#[test]
fn nothing_is_copied_into_itself() {
    let own = Own::new("work-itself");
    own.set(r"key\deep", "x", kinds::SZ, &[]);
    own.set("", "value", kinds::SZ, &[]);
    let user = Fake::pressing(Some(0));
    let work = Work::new(STORE, &user);
    let deep = own.0.join(r"KEY\deep");
    for (name, to) in [("key", &own.0), ("key", &deep), ("value", &own.0)] {
        let refused = work.copy(&own.0, &names(&[name]), (STORE, to), true);
        assert!(refused.is_err(), "{name} to {}", to.text());
    }
    assert_eq!(own.names(), ["key", "value"]);
    assert!(STORE.has_key(&deep));
}

/// The user's root is a key of HKEY_USERS too, and most keys are in both views: what would be moved onto
/// itself is refused before anything is touched.
#[test]
fn what_is_moved_onto_itself_under_another_name_is_still_there() {
    let own = Own::new("work-alias");
    own.set(r"key\deep", "x", kinds::SZ, &data::text_bytes("x"));
    own.set("", "value", kinds::SZ, &data::text_bytes("v"));
    let users = STORE.list(&Place::new(Root::Users, "")).unwrap();
    let alias = (users.iter())
        .map(|user| Place::new(Root::Users, &user.name).join(&own.0.key))
        .find(|place| STORE.has_key(place))
        .unwrap();
    let user = Fake::pressing(Some(0));
    let both = names(&["key", "value"]);
    let view = Store { view: View::Bits32 };
    let work = Work::new(STORE, &user);
    for (store, to) in [(STORE, &alias), (view, &own.0), (view, &alias)] {
        for name in ["key", "value"] {
            let refused = work.copy(&own.0, &names(&[name]), (store, to), true);
            let error = refused.unwrap_err();
            assert!(error.message.contains("into itself"), "{}", error.message);
        }
        assert!(work.copy(&own.0, &both, (store, to), false).is_err());
    }
    assert!(user.asked.borrow().is_empty());
    assert_eq!(own.names(), ["key", "value"]);
    let deep = STORE.value(&own.0.join(r"key\deep"), "x").unwrap();
    assert_eq!(deep.unwrap().data, data::text_bytes("x"));
}

/// A key no one but the system writes: refused to the tests, so it goes the administrator's way - as far
/// as the fake, which keeps the file and cannot make the key: so it is not there afterwards, and said so.
#[test]
fn what_the_rights_refuse_is_asked_about_and_handed_over() {
    let place = Place::new(Root::LocalMachine, r"SECURITY\nc-never");
    let change = [Section::key(place.clone()).value("a", Some(text("b")))];
    let no = Fake::pressing(None);
    let refused = Work::new(STORE, &no).change(&change).unwrap_err();
    assert_eq!(refused.kind, ErrorKind::Cancelled);
    assert!(no.handed.borrow().is_empty());
    assert!(no.asked.borrow()[0].contains(r"SECURITY\nc-never"));
    let yes = Fake::pressing(Some(0));
    let unseen = |error: Error| assert!(error.message.contains("not as asked"), "{error:?}");
    unseen(Work::new(STORE, &yes).change(&change).unwrap_err());
    let store = Store { view: View::Bits32 };
    unseen(Work::new(store, &yes).change(&change).unwrap_err());
    let handed = yes.handed.borrow();
    assert_eq!(handed[0], format!("/reg:64 {change:?}"));
    // By the key's real place, with no view put on it again.
    assert_eq!(handed[1], format!("/reg:64 {change:?}"));
    let failing = Fake {
        code: 1,
        ..Fake::pressing(Some(0))
    };
    let error = Work::new(STORE, &failing).change(&change).unwrap_err();
    assert!(error.message.ends_with(": 1"), "{}", error.message);
}

#[test]
fn a_copy_that_is_not_whole_keeps_its_source() {
    let own = Own::new("work-whole");
    own.set("", "x", kinds::SZ, &[]);
    let user = Fake::pressing(Some(0));
    let work = Work::new(STORE, &user);
    let copied = [Section::key(own.0.clone()).value("y", Some(text("y")))];
    let deleted = [Section::key(own.0.clone()).value("x", None)];
    let still: Still = &|| Ok(());
    for admin in [false, true] {
        let refused = work.delete_copied(&copied, work, &deleted, admin, still);
        assert!(refused.is_err());
    }
    assert_eq!(own.names(), ["x"]);
}

/// A value's name may have a `\` in it, and read as a path name a key.
#[test]
fn a_value_named_as_a_path_is_no_key() {
    let own = Own::new("work-path");
    own.set(r"Shell\Open", "x", kinds::SZ, &[]);
    own.set("", r"Shell\Open", kinds::SZ, &data::text_bytes("v"));
    let user = Fake::pressing(Some(0));
    let work = Work::new(STORE, &user);
    let name = names(&[r"Shell\Open"]);
    let target = work.target(&own.0, &name[0]).unwrap();
    assert_eq!(target, Target::Value(name[0].clone()));
    work.delete(&own.0, &name, false).unwrap();
    assert_eq!(own.names(), ["Shell"]);
    assert!(STORE.has_key(&own.0.join(r"Shell\Open")));
    let missing = work.delete(&own.0, &name, false).unwrap_err();
    assert_eq!(missing.kind, ErrorKind::NotFound);
}

/// The registry tells the Kelvin sign from `k`, whatever a text's lower case is.
#[test]
fn a_rename_takes_names_for_one_as_the_registry_does() {
    let own = Own::new("work-kelvin");
    own.set("", "k", kinds::SZ, &data::text_bytes("k"));
    own.set("", "\u{212A}", kinds::SZ, &data::text_bytes("sign"));
    let user = Fake::pressing(None);
    let work = Work::new(STORE, &user);
    let taken = work.rename(&own.0, "k", "\u{212A}").unwrap_err();
    assert_eq!(taken.kind, ErrorKind::Exists);
    let value = |name: &str| STORE.value(&own.0, name).unwrap().unwrap().data;
    assert_eq!(value("k"), data::text_bytes("k"));
    assert_eq!(value("\u{212A}"), data::text_bytes("sign"));
}

#[test]
fn a_change_left_half_way_says_so() {
    let own = Own::new("work-half");
    let user = Fake::pressing(None);
    let first = Section::key(own.0.join("a"));
    let second = Section::key(own.0.join("b"));
    user.steps.set(2);
    let error = Work::new(STORE, &user)
        .change(&[first.clone(), second.clone()])
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Other);
    assert!(error.message.starts_with("A part"), "{}", error.message);
    // Stopped, it names where the change began.
    let named = format!(": {}", first.place.text());
    assert!(error.message.ends_with(&named), "{}", error.message);
    assert_eq!(own.names(), ["a"]);
    user.steps.set(1);
    let error = Work::new(STORE, &user).change(&[second]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Cancelled, "nothing was made");
    // Refused half way, and the administrator's question too.
    user.steps.set(u64::MAX);
    let denied = Section::key(Place::new(Root::LocalMachine, r"SECURITY\nc-never"));
    let error = Work::new(STORE, &user)
        .change(&[Section::deleted(own.0.join("a")), denied])
        .unwrap_err();
    assert!(error.message.starts_with("A part"), "{}", error.message);
}

#[test]
fn a_failure_as_the_user_reads_it() {
    let kind = |kind: io::ErrorKind| told(&kind.into(), "x").kind;
    assert_eq!(kind(io::ErrorKind::Interrupted), ErrorKind::Cancelled);
    assert_eq!(kind(io::ErrorKind::NotFound), ErrorKind::NotFound);
    assert_eq!(kind(io::ErrorKind::PermissionDenied), ErrorKind::Denied);
    assert_eq!(kind(io::ErrorKind::Unsupported), ErrorKind::Unsupported);
    assert_eq!(kind(io::ErrorKind::OutOfMemory), ErrorKind::Other);
    let odd = told(&io::ErrorKind::InvalidFilename.into(), "a\0b");
    assert_eq!(odd.kind, ErrorKind::Unsupported);
    assert!(odd.message.ends_with("a\u{2400}b"), "{}", odd.message);
}
