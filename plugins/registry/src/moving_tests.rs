use nc_plugin_sdk::system::registry::kinds;

use super::*;
use crate::data;
use crate::store::tests::{Own, STORE};
use crate::work::tests::Fake;

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

fn text(text: &str) -> Option<(u32, Vec<u8>)> {
    Some((kinds::SZ, data::text_bytes(text)))
}

fn value(place: &Place, name: &str) -> Option<(u32, Vec<u8>)> {
    let there = STORE
        .has_key(place)
        .then(|| STORE.value(place, name).unwrap());
    there.flatten().map(|value| (value.kind, value.data))
}

/// Esc at any step: every value is where it was or where it goes.
#[test]
fn a_move_left_at_any_step_loses_nothing() {
    let mut steps = 1;
    loop {
        let own = Own::new(&format!("moving-{steps}"));
        let (from, to) = (own.0.join("from"), own.0.join("to"));
        let values = [
            ("key", "a"),
            (r"key\one", "b"),
            (r"key\two", "c"),
            ("", "d"),
        ];
        for (key, name) in values {
            let place = if key.is_empty() {
                from.clone()
            } else {
                from.join(key)
            };
            let section = Section::key(place).value(name, text(name));
            STORE.apply(&[section], &mut |_| false).unwrap();
        }
        let user = Fake::pressing(Some(0));
        user.steps.set(steps);
        let both = names(&["key", "d"]);
        let moved = Work::new(STORE, &user).copy(&from, &both, (STORE, &to), true);
        for (key, name) in values {
            let at = |root: &Place| match key {
                "" => value(root, name),
                key => value(&root.join(key), name),
            };
            let there = at(&from).or_else(|| at(&to));
            assert_eq!(there, text(name), "{key} {name} at the step {steps}");
        }
        if moved.is_ok() {
            assert!(!STORE.has_key(&from.join("key")) && steps > 5);
            break;
        }
        steps += 1;
    }
}

/// What another program writes while the question stands is copied too.
#[test]
fn a_move_takes_what_was_written_while_it_asked() {
    let own = Own::new("moving-asked");
    own.set(r"from\key", "x", kinds::SZ, &data::text_bytes("x"));
    own.set(r"to\key", "x", kinds::SZ, &data::text_bytes("old"));
    let (from, to) = (own.0.join("from"), own.0.join("to"));
    let user = Fake::pressing(Some(0));
    let late = [Section::key(from.join("key")).value("late", text("late"))];
    *user.meanwhile.borrow_mut() = Some(Box::new(move || {
        STORE.apply(&late, &mut |_| false).unwrap();
    }));
    let work = Work::new(STORE, &user);
    work.copy(&from, &names(&["key"]), (STORE, &to), true)
        .unwrap();
    assert_eq!(value(&to.join("key"), "late"), text("late"));
    assert_eq!(value(&to.join("key"), "x"), text("x"));
    assert!(!STORE.has_key(&from.join("key")));
}

#[test]
fn what_changed_since_it_was_copied_stays() {
    let own = Own::new("moving-changed");
    own.set(r"key\deep", "x", kinds::SZ, &data::text_bytes("x"));
    own.set("", "v", kinds::SZ, &data::text_bytes("v"));
    let user = Fake::pressing(Some(0));
    let work = Work::new(STORE, &user);
    let to = own.0.join("to");
    let targets = [Target::Key("key".into()), Target::Value("v".into())];
    let copied = work.read(&own.0, &targets, &to).unwrap();
    assert_eq!(copied[0].place, to, "the values first");
    let unchanged = || work.unchanged(&own.0, &targets, &to, &copied);
    unchanged().unwrap();
    // Half deleted already: nothing more than the copy has.
    let delete = |section: Section| STORE.apply(&[section], &mut |_| false).unwrap();
    delete(Section::key(own.0.clone()).value("v", None));
    delete(Section::deleted(own.0.join(r"key\deep")));
    unchanged().unwrap();
    own.set("", "v", kinds::SZ, &data::text_bytes("other"));
    assert!(unchanged().is_err(), "another value");
    own.set("", "v", kinds::SZ, &data::text_bytes("v"));
    unchanged().unwrap();
    own.set("key", "new", kinds::SZ, &[]);
    assert!(unchanged().is_err(), "a new value");
    delete(Section::key(own.0.join("key")).value("new", None));
    own.set(r"key\new", "", kinds::SZ, &[]);
    assert!(unchanged().is_err(), "a new key");
    // The deletion itself asks.
    for admin in [false, true] {
        let all = [Section::deleted(own.0.join("key"))];
        STORE.apply(&copied, &mut |_| false).unwrap();
        let refused = work.delete_copied(&copied, work, &all, admin, &unchanged);
        assert!(refused.is_err());
        assert!(STORE.has_key(&own.0.join(r"key\new")));
    }
}

#[test]
fn a_key_is_not_moved_over_the_one_it_is_in() {
    let own = Own::new("moving-up");
    own.set(r"a\a\b", "x", kinds::SZ, &[]);
    let user = Fake::pressing(Some(0));
    let work = Work::new(STORE, &user);
    let inner = own.0.join("a");
    let one = names(&["a"]);
    assert!(work.copy(&inner, &one, (STORE, &own.0), true).is_err());
    assert!(STORE.has_key(&own.0.join(r"a\a\b")));
    work.copy(&inner, &one, (STORE, &own.0), false).unwrap();
    assert!(STORE.has_key(&own.0.join(r"a\b")));
}

/// A value is in its key alone: copied into a key under it, it is not copied into itself.
#[test]
fn a_value_is_copied_into_a_key_under_its_own() {
    let own = Own::new("moving-down");
    own.set("", "v", kinds::SZ, &data::text_bytes("v"));
    own.set("sub", "", kinds::SZ, &[]);
    let user = Fake::pressing(Some(0));
    let work = Work::new(STORE, &user);
    let sub = own.0.join("sub");
    work.copy(&own.0, &names(&["v"]), (STORE, &sub), true)
        .unwrap();
    assert_eq!(value(&sub, "v"), text("v"));
    assert_eq!(own.names(), ["sub"], "moved");
    // And back up into the key it is in.
    work.copy(&sub, &names(&["v"]), (STORE, &own.0), false)
        .unwrap();
    assert_eq!(value(&own.0, "v"), text("v"));
}

/// Read only: refused before anything is asked or copied.
#[test]
fn a_link_is_not_moved() {
    let own = Own::new("moving-link");
    let system = Place::new(
        nc_plugin_sdk::system::registry::Root::LocalMachine,
        "SYSTEM",
    );
    let user = Fake::pressing(Some(0));
    let link = names(&["CurrentControlSet"]);
    let refused = Work::new(STORE, &user).copy(&system, &link, (STORE, &own.0), true);
    assert_eq!(refused.unwrap_err().kind, ErrorKind::Unsupported);
    assert!(user.asked.borrow().is_empty() && own.names().is_empty());
}

/// Where the registry does not rename: as the administrator does it, by a copy.
#[test]
fn a_key_is_renamed_by_a_copy_only_to_another_name() {
    let own = Own::new("moving-rename");
    own.set(r"old\deep", "x", kinds::SZ, &data::text_bytes("x"));
    let user = Fake::pressing(Some(0));
    let work = Work::new(STORE, &user);
    let (old, new) = (own.0.join("old"), own.0.join("new"));
    let copied = work.key_sections(&old, &new).unwrap();
    work.change_as_admin(&copied).unwrap();
    let still = || covered(&work.key_sections(&old, &new)?, &copied);
    let deleted = [Section::deleted(old.clone())];
    work.delete_copied(&copied, work, &deleted, true, &still)
        .unwrap();
    assert_eq!(own.names(), ["new"]);
    assert_eq!(value(&new.join("deep"), "x"), text("x"));
    assert_eq!(user.handed.borrow().len(), 2);
    work.rename_key(&new, "NEW").unwrap();
    assert_eq!(
        own.names(),
        ["NEW"],
        "its case alone, by a free name between"
    );
    assert_eq!(value(&own.0.join(r"NEW\deep"), "x"), text("x"));
}
