//! The registry's calls on a key of the test's own under HKEY_CURRENT_USER, deleted as the test ends.

use super::*;

/// The test's key `Software\NovaCommander-tests\sdk-<process>-<name>`, deleted with all under it.
struct Own(String);

impl Own {
    fn new(name: &str) -> Self {
        let path = format!(
            r"Software\NovaCommander-tests\sdk-{}-{name}",
            std::process::id()
        );
        Key::create(Root::CurrentUser, &path, View::Native).unwrap();
        Own(path)
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        let (parent, name) = self.0.rsplit_once('\\').unwrap();
        if let Ok(key) = Key::open(Root::CurrentUser, parent, View::Native, true) {
            let _ = key.delete_tree(name, &mut |_| false, &mut 0);
            if key.subkeys().is_ok_and(|keys| keys.is_empty()) {
                drop(key);
                // Only while empty: a test running beside this one may have made its key meanwhile,
                // and the system deletes no key with one in it.
                let only_itself = &mut |name: &str| name != "NovaCommander-tests";
                if let Ok(software) = Key::open(Root::CurrentUser, "Software", View::Native, true) {
                    let _ = software.delete_tree("NovaCommander-tests", only_itself, &mut 0);
                }
            }
        }
    }
}

#[test]
fn roots_by_either_name() {
    assert_eq!(Root::parse("hkcu"), Some(Root::CurrentUser));
    assert_eq!(Root::parse("HKEY_LOCAL_MACHINE"), Some(Root::LocalMachine));
    assert_eq!(Root::parse("HKU"), Some(Root::Users));
    assert_eq!(Root::parse("HKEY_NONE"), None);
    for root in Root::ALL {
        assert_eq!(Root::parse(root.name()), Some(root));
        assert_eq!(Root::parse(root.short()), Some(root));
    }
}

#[test]
fn values_are_set_read_listed_and_deleted() {
    let own = Own::new("values");
    let key = Key::open(Root::CurrentUser, &own.0, View::Native, true).unwrap();
    key.set("", kinds::SZ, &[b'd', 0, 0, 0]).unwrap();
    key.set("number", kinds::DWORD, &7u32.to_le_bytes())
        .unwrap();
    let big = vec![0xABu8; 5000];
    key.set("big", kinds::BINARY, &big).unwrap();
    let values = key.values().unwrap();
    let names: Vec<&str> = values.iter().map(|value| value.name.as_str()).collect();
    assert_eq!(names, ["", "number", "big"]);
    assert_eq!(values[2].data, big);
    let number = key.value("number").unwrap().unwrap();
    assert_eq!(
        (number.kind, number.data),
        (kinds::DWORD, 7u32.to_le_bytes().to_vec())
    );
    assert_eq!(key.value("big").unwrap().unwrap().data.len(), 5000);
    assert_eq!(key.value("none").unwrap(), None);
    key.delete_value("number").unwrap();
    assert_eq!(key.value("number").unwrap(), None);
    assert!(key.delete_value("number").is_err());
    assert!(key.written().unwrap().is_some());
}

#[test]
fn keys_are_made_listed_renamed_and_deleted() {
    let own = Own::new("keys");
    Key::create(
        Root::CurrentUser,
        &format!(r"{}\a\deep", own.0),
        View::Native,
    )
    .unwrap();
    Key::create(Root::CurrentUser, &format!(r"{}\b", own.0), View::Native).unwrap();
    let key = Key::open(Root::CurrentUser, &own.0, View::Native, true).unwrap();
    let names = |key: &Key| -> Vec<String> {
        let mut names: Vec<String> = key
            .subkeys()
            .unwrap()
            .into_iter()
            .map(|sub| sub.name)
            .collect();
        names.sort();
        names
    };
    assert_eq!(names(&key), ["a", "b"]);
    assert!(key.subkeys().unwrap()[0].written.is_some());
    key.rename("b", "c").unwrap();
    assert_eq!(names(&key), ["a", "c"]);
    assert!(!key.is_link("a").unwrap());
    let mut gone = 0;
    let stopped = key.delete_tree("a", &mut |name| name == "deep", &mut gone);
    assert_eq!(stopped.unwrap_err().kind(), io::ErrorKind::Interrupted);
    assert_eq!(names(&key), ["a", "c"], "stopped before anything went");
    assert_eq!(gone, 0);
    key.delete_tree("a", &mut |_| false, &mut gone).unwrap();
    assert_eq!(gone, 2);
    assert_eq!(names(&key), ["c"]);
    assert!(
        key.delete_tree("", &mut |_| false, &mut 0).is_err(),
        "never the key's own content"
    );
    assert!(
        Key::open(
            Root::CurrentUser,
            &format!(r"{}\a", own.0),
            View::Native,
            false
        )
        .is_err()
    );
}

/// The key is opened for reading: even a broken guard could delete nothing.
#[test]
fn a_symbolic_link_is_told_and_never_gone_through() {
    let system = Key::open(Root::LocalMachine, "SYSTEM", View::Native, false).unwrap();
    assert!(system.is_link("CurrentControlSet").unwrap());
    let mut asked = Vec::new();
    let mut ask = |name: &str| {
        asked.push(name.to_string());
        false
    };
    let refused = system.delete_tree("CurrentControlSet", &mut ask, &mut 0);
    assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::Unsupported);
    assert_eq!(asked, ["CurrentControlSet"], "nothing under it was reached");
}

#[test]
fn a_view_is_kept_by_its_key() {
    let key = Key::open(Root::LocalMachine, "Software", View::Bits32, false).unwrap();
    assert!(!key.subkeys().unwrap().is_empty());
    let key = Key::open(Root::LocalMachine, "Software", View::Bits64, false).unwrap();
    assert!(
        key.subkeys()
            .unwrap()
            .iter()
            .any(|sub| sub.name == "Microsoft")
    );
}

/// Cut at its NUL, such a name would be its neighbour's.
#[test]
fn a_name_no_text_holds_is_never_anothers() {
    let own = Own::new("odd");
    let key = Key::open(Root::CurrentUser, &own.0, View::Native, true).unwrap();
    key.set("a", kinds::SZ, &[]).unwrap();
    let refused = |result: io::Result<()>| result.unwrap_err().kind();
    let odd = io::ErrorKind::InvalidFilename;
    assert_eq!(refused(key.delete_value("a\0b")), odd);
    assert_eq!(refused(key.set("a\0b", kinds::SZ, &[])), odd);
    assert_eq!(refused(key.rename("a\0b", "c")), odd);
    let gone = key.delete_tree("a\0b", &mut |_| false, &mut 0);
    assert_eq!(refused(gone), odd);
    assert!(key.value("a").unwrap().is_some());
    assert_eq!(name_of(&[0x61, 0xD800]), "a\u{FFFD}\0");
    assert_eq!(name_of(&[0x61, 0, 0x62]), "a\0b");
    assert_eq!(name_of(&[0x61]), "a");
}

#[test]
fn names_are_one_in_any_case_as_the_registry_takes_them() {
    assert!(same_name("Abc\u{457}", "aBC\u{407}"));
    assert!(!same_name("k", "\u{212A}"), "the Kelvin sign is no k here");
    assert!(!same_name("a", "ab") && !same_name("", "a") && same_name("", ""));
    let own = Own::new("case");
    let key = Key::open(Root::CurrentUser, &own.0, View::Native, true).unwrap();
    for name in ["k", "\u{212A}", "\u{457}", "\u{407}"] {
        key.set(name, kinds::SZ, &[]).unwrap();
    }
    assert_eq!(key.values().unwrap().len(), 3);
}

#[test]
fn a_key_tells_where_it_really_is() {
    let own = Own::new("real");
    let open = |view| Key::open(Root::CurrentUser, &own.0, view, false).unwrap();
    // The system tells each name in the case its key was made with (`SOFTWARE` on some machines).
    let lower = |text: &str| text.to_lowercase();
    let (root, path) = open(View::Native).real().unwrap();
    assert_eq!(root, Root::Users);
    assert!(lower(&path).ends_with(&lower(&own.0)), "{path}");
    let (_, user) = Key::of_current_user().unwrap().real().unwrap();
    assert_eq!(lower(&path), lower(&format!(r"{user}\{}", own.0)));
    assert_eq!(open(View::Bits32).real().unwrap(), (root, path.clone()));
    let again = Key::open(Root::Users, &path, View::Native, false).unwrap();
    assert_eq!(again.real().unwrap(), (root, path));
    let software = Key::open(Root::LocalMachine, "Software", View::Bits32, false).unwrap();
    let (root, path) = software.real().unwrap();
    assert_eq!(root, Root::LocalMachine);
    assert!(path.to_lowercase().ends_with("wow6432node"), "{path}");
    let long = format!(r"{}\{}", own.0, ["x".repeat(200).as_str(); 5].join(r"\"));
    let key = Key::create(Root::CurrentUser, &long, View::Native).unwrap();
    assert!(lower(&key.real().unwrap().1).ends_with(&lower(&long)));
    assert_eq!(root_of(r"\REGISTRY\A\x"), None);
    assert_eq!(root_of("elsewhere"), None);
    assert_eq!(
        root_of(r"\Registry\Machine"),
        Some((Root::LocalMachine, String::new()))
    );
}

#[test]
fn file_times_are_since_1601() {
    let unix = FILETIME {
        dwLowDateTime: 0xD53E_8000,
        dwHighDateTime: 0x019D_B1DE,
    };
    assert_eq!(time(unix), Some(SystemTime::UNIX_EPOCH));
    let early = FILETIME {
        dwLowDateTime: 1,
        dwHighDateTime: 0,
    };
    assert_eq!(time(early), None);
    // A tick is 100 ns: ten million of them a second.
    let second = FILETIME {
        dwLowDateTime: 0xD53E_8000 + 10_000_000,
        dwHighDateTime: 0x019D_B1DE,
    };
    let after = SystemTime::UNIX_EPOCH + Duration::from_secs(1);
    assert_eq!(time(second), Some(after));
}

/// The system's own path: `\REGISTRY`, then the hive, then the key whole with all its parts.
#[test]
fn a_keys_own_path_names_its_root() {
    let user = root_of(r"\REGISTRY\USER\S-1-5\Software\x");
    assert_eq!(user, Some((Root::Users, r"S-1-5\Software\x".to_string())));
    let machine = root_of(r"\registry\machine\SOFTWARE");
    assert_eq!(machine, Some((Root::LocalMachine, "SOFTWARE".to_string())));
    assert_eq!(root_of(r"\Elsewhere\MACHINE\SOFTWARE"), None);
    assert_eq!(root_of(r"REGISTRY\MACHINE\SOFTWARE"), None);
    assert_eq!(root_of(r"\REGISTRY"), None);
}
