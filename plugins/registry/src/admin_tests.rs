use nc_plugin_sdk::system::registry::{Root, kinds};

use super::*;
use crate::data;
use crate::store::tests::{Own, STORE};
use crate::work::tests::Fake;

#[test]
fn the_file_handed_over_is_gone_after() {
    let handed = Handed::new(b"x").unwrap();
    let path = handed.path.clone();
    assert_eq!(fs::read(&path).unwrap(), b"x");
    drop(handed);
    assert!(!path.exists());
}

/// The administrator may be another user: the file never says `HKEY_CURRENT_USER`.
#[test]
fn the_users_keys_are_handed_over_by_their_real_place() {
    let own = Own::new("admin-real");
    own.set("gone", "x", kinds::SZ, &[]);
    let user = Fake::pressing(None);
    let sections = [
        Section::deleted(own.0.join("gone")),
        Section::key(own.0.join(r"new\deep")).value("a", Some((kinds::SZ, vec![]))),
    ];
    let work = Work::new(STORE, &user);
    work.change_as_admin(&sections).unwrap();
    let handed = user.handed.borrow();
    assert!(!handed[0].contains("CurrentUser"), "{}", handed[0]);
    assert!(handed[0].contains("root: Users"), "{}", handed[0]);
    assert_eq!(own.names(), ["new"]);
}

/// A good exit code is not taken for the change.
#[test]
fn what_is_not_there_afterwards_was_not_changed() {
    let own = Own::new("admin-idle");
    own.set("key", "x", kinds::SZ, &[]);
    let user = Fake {
        idle: true,
        ..Fake::pressing(None)
    };
    let work = Work::new(STORE, &user);
    for section in [
        Section::deleted(own.0.join("key")),
        Section::key(own.0.join("new")),
    ] {
        let error = work.change_as_admin(&[section]).unwrap_err();
        assert!(error.message.contains("not changed"), "{}", error.message);
    }
    assert_eq!(own.names(), ["key"]);
}

#[test]
fn the_last_change_of_a_key_is_the_one_looked_for() {
    let own = Own::new("admin-undone");
    own.set("a", "x", kinds::SZ, &data::text_bytes("2"));
    let user = Fake::pressing(None);
    let work = Work::new(STORE, &user);
    let (a, b) = (own.0.join("a"), own.0.join("b"));
    let value = |place: &Place, text: &str| {
        Section::key(place.clone()).value("x", Some((kinds::SZ, data::text_bytes(text))))
    };
    let made_again = [
        Section::deleted(own.0.clone()),
        value(&a, "1"),
        value(&a, "2"),
    ];
    assert_eq!(work.undone(&made_again), None);
    let deleted_after = [value(&b.join("c"), "1"), Section::deleted(b.clone())];
    assert_eq!(work.undone(&deleted_after), None);
    let both = [Section::deleted(a.clone()), Section::deleted(b.clone())];
    assert_eq!(work.undone(&both), Some(a.clone()));
    let parent_first = [value(&own.0, "1"), value(&a, "2")];
    assert_eq!(work.undone(&parent_first), Some(own.0.clone()));
    assert_eq!(work.undone(&[value(&a, "1")]), Some(a));
}

/// The registry takes names in any case: a later change of a key in another case is still its change.
#[test]
fn the_last_change_of_a_key_is_found_in_any_case() {
    let own = Own::new("admin-case");
    own.set("a", "x", kinds::SZ, &data::text_bytes("2"));
    let user = Fake::pressing(None);
    let work = Work::new(STORE, &user);
    let upper = |place: &Place| Place::new(place.root, &place.key.to_uppercase());
    let (a, b) = (own.0.join("a"), own.0.join("b"));
    let value = |place: &Place, text: &str| {
        Section::key(place.clone()).value("x", Some((kinds::SZ, data::text_bytes(text))))
    };
    // Made again after it was deleted, the deletion named in capitals.
    let made_again = [Section::deleted(upper(&a)), value(&a, "2")];
    assert_eq!(work.undone(&made_again), None);
    // Deleted after, in capitals: what was made in it is not looked for.
    let deleted_after = [value(&b.join("c"), "1"), Section::deleted(upper(&b))];
    assert_eq!(work.undone(&deleted_after), None);
}

/// Only a deletion is looked at for links: a value set through one is the key it points to. The fake
/// does nothing as administrator here, so the system's key is only read.
#[test]
fn a_value_set_through_a_link_is_handed_over() {
    let user = Fake {
        idle: true,
        ..Fake::pressing(None)
    };
    let link = Place::new(Root::LocalMachine, r"SYSTEM\CurrentControlSet");
    let section = Section::key(link).value("nc-never", Some((kinds::SZ, vec![])));
    let work = Work::new(STORE, &user);
    let error = work.change_as_admin(&[section]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Other, "{}", error.message);
    assert!(error.message.contains("not as asked"), "{}", error.message);
    assert_eq!(user.handed.borrow().len(), 1);
}

/// Read only: refused before the file is made.
#[test]
fn a_link_is_never_handed_over_to_be_deleted() {
    let user = Fake::pressing(None);
    let link = Place::new(Root::LocalMachine, r"SYSTEM\CurrentControlSet");
    let work = Work::new(STORE, &user);
    let refused = work.change_as_admin(&[Section::deleted(link)]).unwrap_err();
    assert_eq!(refused.kind, ErrorKind::Unsupported);
    assert!(user.handed.borrow().is_empty());
}
