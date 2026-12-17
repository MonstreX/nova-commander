//! The registry's own, on a key of each test's under HKEY_CURRENT_USER, deleted as the test ends.

use nc_plugin_sdk::system::registry::kinds;

use super::*;

pub const STORE: Store = Store { view: View::Native };

/// The test's key `Software\NovaCommander-tests\plugin-<process>-<name>`, deleted with all under it.
pub struct Own(pub Place);

impl Own {
    pub fn new(name: &str) -> Self {
        let key = format!(
            r"Software\NovaCommander-tests\plugin-{}-{name}",
            std::process::id()
        );
        let place = Place::new(Root::CurrentUser, &key);
        let made = STORE.apply(&[Section::key(place.clone())], &mut |_| false);
        made.unwrap();
        Self(place)
    }

    /// A value set in the key `key` under the test's (empty: the test's).
    pub fn set(&self, key: &str, name: &str, kind: u32, data: &[u8]) {
        let place = match key {
            "" => self.0.clone(),
            key => self.0.join(key),
        };
        let section = Section::key(place).value(name, Some((kind, data.to_vec())));
        STORE.apply(&[section], &mut |_| false).unwrap();
    }

    pub fn names(&self) -> Vec<String> {
        let listed = STORE.list(&self.0).unwrap();
        let mut names: Vec<String> = listed.into_iter().map(|entry| entry.name).collect();
        names.sort();
        names
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        let _ = STORE.apply(&[Section::deleted(self.0.clone())], &mut |_| false);
        let (parent, _) = self.0.parent().unwrap();
        let (software, _) = parent.parent().unwrap();
        // Only while empty: a test running beside this one may have made its key meanwhile, and the
        // system deletes no key with one in it.
        let only_itself = &mut |name: &str| name != "NovaCommander-tests";
        if let Ok(software) = Key::open(Root::CurrentUser, &software.key, View::Native, true) {
            let _ = software.delete_tree("NovaCommander-tests", only_itself, &mut 0);
        }
    }
}

#[test]
fn a_key_is_listed_with_its_values() {
    let own = Own::new("list");
    own.set("", "", kinds::SZ, &data::text_bytes("default"));
    own.set("", "n", kinds::DWORD, &[7, 0, 0, 0]);
    own.set("text/html", "", kinds::SZ, &data::text_bytes("sub's"));
    let entries = STORE.list(&own.0).unwrap();
    let find = |name: &str| entries.iter().find(|entry| entry.name == name).unwrap();
    let sub = find("text\u{2215}html");
    assert!(sub.is_dir && sub.modified.is_some());
    assert_eq!(sub.description, "sub's");
    let default = find("(Default)");
    assert_eq!((default.is_dir, default.size), (false, 7));
    assert_eq!(default.columns, ["REG_SZ"]);
    let number = find("n");
    assert_eq!(number.description, "0x00000007 (7)");
    assert_eq!(number.size, 1);
    // A value has its key's time: the registry keeps no time of its own for it.
    assert!(number.modified.is_some());
    for entry in &entries {
        let told = STORE.stat(&own.0, &entry.name).unwrap();
        assert_eq!((told.is_dir, told.size), (entry.is_dir, entry.size));
        assert_eq!(
            told.description,
            if entry.is_dir { "" } else { &entry.description }
        );
    }
    let missing = STORE.stat(&own.0, "none").unwrap_err();
    assert_eq!(missing.kind(), io::ErrorKind::NotFound);
}

#[test]
fn a_value_named_as_a_key_is_told_from_it() {
    let own = Own::new("same");
    own.set("same", "", kinds::SZ, &data::text_bytes("in the key"));
    own.set("", "same", kinds::SZ, &data::text_bytes("the value"));
    assert_eq!(own.names(), ["same", "same (value)"]);
    let target = |name: &str| STORE.target(&own.0, name).unwrap();
    assert_eq!(target("same"), Some(Target::Key("same".to_string())));
    assert_eq!(
        target("same (value)"),
        Some(Target::Value("same".to_string()))
    );
    assert_eq!(target("(Default)"), None);
    assert_eq!(target("none"), None);
}

#[test]
fn a_key_copied_by_its_sections_is_the_same() {
    let own = Own::new("copy");
    own.set(r"from\deep", "x", kinds::BINARY, &[1, 2]);
    own.set("from", "", kinds::SZ, &data::text_bytes("d"));
    let (from, to) = (own.0.join("from"), own.0.join("to"));
    let sections = STORE.sections(&from, &to, &mut |_| false).unwrap();
    assert_eq!(sections.len(), 2);
    STORE.apply(&sections, &mut |_| false).unwrap();
    assert!(STORE.holds(&sections));
    let again = STORE.sections(&to, &to, &mut |_| false).unwrap();
    assert_eq!(again, sections);
    assert_eq!(STORE.barrier(&from, &mut |_| false).unwrap(), None);
    own.set(r"to\deep", "x", kinds::BINARY, &[1, 3]);
    assert!(!STORE.holds(&sections), "another value is not the copy");
    let missing = [Section::key(own.0.join("none"))];
    assert!(!STORE.holds(&missing), "a key not there holds nothing");
    let stop = STORE.sections(&from, &to, &mut |name| name.ends_with("deep"));
    assert_eq!(stop.unwrap_err().kind(), io::ErrorKind::Interrupted);
}

#[test]
fn changes_are_done_in_their_order_and_again() {
    let own = Own::new("apply");
    own.set("old", "x", kinds::SZ, &data::text_bytes("x"));
    own.set("", "gone", kinds::SZ, &data::text_bytes("x"));
    let sections = [
        Section::deleted(own.0.join("old")),
        Section::key(own.0.clone())
            .value("gone", None)
            .value("new", Some((kinds::DWORD, vec![1, 0, 0, 0]))),
        Section::key(own.0.join(r"a\b")),
        // Nothing is made to delete a value of it.
        Section::key(own.0.join("never")).value("x", None),
    ];
    // Twice: what is done as administrator does again what was done before the refusal.
    for _ in 0..2 {
        STORE.apply(&sections, &mut |_| false).unwrap();
        assert_eq!(own.names(), ["a", "new"]);
    }
    assert!(STORE.has_key(&own.0.join(r"a\b")));
    let stopped = STORE.apply(&[Section::deleted(own.0.join("a"))], &mut |_| true);
    assert_eq!(stopped.unwrap_err().kind(), io::ErrorKind::Interrupted);
    assert!(STORE.has_key(&own.0.join("a")));
}

#[test]
fn a_key_is_renamed_and_a_root_never_changed() {
    let own = Own::new("rename");
    own.set("a", "x", kinds::SZ, &data::text_bytes("x"));
    STORE.rename_key(&own.0.join("a"), "b").unwrap();
    assert_eq!(own.names(), ["b"]);
    let root = Place::new(Root::CurrentUser, "");
    assert!(STORE.rename_key(&root, "x").is_err());
    let refused = STORE.apply(&[Section::deleted(root)], &mut |_| false);
    assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::InvalidInput);
}

/// The free name between is looked for: one taken already is left as it is.
#[test]
fn a_keys_case_alone_is_changed_past_a_name_taken_between() {
    let own = Own::new("rename-case");
    own.set("a", "x", kinds::SZ, &data::text_bytes("renamed"));
    own.set("A.nc-case-1", "x", kinds::SZ, &data::text_bytes("stays"));
    STORE.rename_key(&own.0.join("a"), "A").unwrap();
    assert_eq!(own.names(), ["A", "A.nc-case-1"]);
    let value = |key: &str| STORE.value(&own.0.join(key), "x").unwrap().unwrap();
    assert_eq!(value("A").data, data::text_bytes("renamed"));
    assert_eq!(value("A.nc-case-1").data, data::text_bytes("stays"));
}

#[test]
fn a_value_is_named_as_the_panel_shows_it() {
    let own = Own::new("shown");
    own.set("same", "", kinds::SZ, &[]);
    own.set("", "same", kinds::SZ, &[]);
    own.set("", "a/b", kinds::SZ, &[]);
    own.set("", "", kinds::SZ, &[]);
    assert_eq!(STORE.value_shown(&own.0, "same"), "same (value)");
    assert_eq!(STORE.value_shown(&own.0, "a/b"), "a\u{2215}b");
    assert_eq!(STORE.value_shown(&own.0, ""), "(Default)");
    // Not there, or its key not read: by its own name.
    assert_eq!(STORE.value_shown(&own.0, "x/y"), "x\u{2215}y");
    assert_eq!(STORE.value_shown(&own.0.join("none"), "same"), "same");
}

/// Read only: the system's own link is never exported through.
#[test]
fn a_symbolic_link_is_told() {
    let system = Place::new(Root::LocalMachine, "SYSTEM");
    assert!(STORE.is_link(&system.join("CurrentControlSet")).unwrap());
    assert!(!STORE.is_link(&system).unwrap());
    let control = system.join("CurrentControlSet");
    let found = STORE.barrier(&control, &mut |_| false).unwrap();
    assert_eq!(found, Some((io::ErrorKind::Unsupported, control)));
    let odd = system.join("a\0b");
    let found = STORE.barrier(&odd, &mut |_| false).unwrap();
    assert_eq!(found, Some((io::ErrorKind::InvalidFilename, odd)));
    assert!(!STORE.is_link(&Place::new(Root::LocalMachine, "")).unwrap());
}

/// Only asked: nothing of the system's is renamed.
#[test]
fn a_key_the_32_bit_view_has_elsewhere_is_not_in_place() {
    let view = Store { view: View::Bits32 };
    let classes = Place::new(Root::LocalMachine, r"SOFTWARE\Classes\CLSID");
    assert!(!view.is_in_place(&classes).unwrap());
    assert!(STORE.is_in_place(&classes).unwrap());
    let own = Own::new("in-place");
    assert!(view.is_in_place(&own.0).unwrap());
    own.set("a", "x", kinds::SZ, &[]);
    view.rename_key(&own.0.join("a"), "b").unwrap();
    assert_eq!(own.names(), ["b"]);
}

#[test]
fn a_key_is_told_by_its_real_place() {
    let own = Own::new("real");
    own.set("a", "x", kinds::SZ, &[]);
    let real = STORE.real(&own.0.join("a")).unwrap();
    assert_eq!(real.root, Root::Users);
    assert!(real.key.starts_with("S-1-") && STORE.has_key(&real));
    let view = Store { view: View::Bits32 };
    assert_eq!(view.real(&own.0.join("a")).unwrap(), real);
    // One not there is where it would be made.
    let made = STORE.real(&own.0.join(r"a\b\c")).unwrap();
    assert_eq!(made, real.join(r"b\c"));
    let software = Place::new(Root::LocalMachine, r"SOFTWARE\nc-never\x");
    assert_eq!(STORE.real(&software).unwrap(), software);
    let there = view.real(&software).unwrap();
    let expected = Place::new(Root::LocalMachine, r"SOFTWARE\WOW6432Node\nc-never\x");
    assert!(there.holds(&expected) && expected.holds(&there));
    let denied = Place::new(Root::LocalMachine, r"SECURITY\nc-never");
    assert_eq!(STORE.real(&denied).unwrap(), denied);
    let user = STORE.real(&Place::new(Root::CurrentUser, "")).unwrap();
    assert!(user.holds(&real) && !user.key.contains('\\'));
    let users = Place::new(Root::Users, "");
    assert_eq!(STORE.real(&users).unwrap(), users);
}

#[test]
fn a_section_the_registry_contradicts() {
    let own = Own::new("contradicts");
    own.set("", "x", kinds::SZ, &data::text_bytes("1"));
    let section = |name: &str, text: &str| {
        Section::key(own.0.clone()).value(name, Some((kinds::SZ, data::text_bytes(text))))
    };
    assert!(!STORE.contradicts(&section("x", "1")));
    assert!(STORE.contradicts(&section("x", "2")));
    assert!(STORE.contradicts(&section("y", "1")));
    assert!(STORE.contradicts(&Section::key(own.0.clone()).value("x", None)));
    let missing = Section::key(own.0.join("none"));
    assert!(STORE.contradicts(&missing));
    assert!(!STORE.contradicts(&missing.value("x", None)));
    // A key there, its values not to be read by the tests.
    let denied = Section::key(Place::new(Root::LocalMachine, "SECURITY"));
    let denied = denied.value("x", Some((kinds::SZ, vec![])));
    assert!(!STORE.contradicts(&denied), "not read, not told");
}

#[test]
fn the_top_lists_the_roots() {
    let names: Vec<String> = Store::roots().into_iter().map(|entry| entry.name).collect();
    assert_eq!(names.len(), 5);
    assert!(names.contains(&"HKEY_LOCAL_MACHINE".to_string()));
}
