//! The library on Linux (far2l's arclite): `7z.so` of the preferred folder, else of the plugin's, else of
//! the system's (the development machine's WSL: p7zip's `/usr/lib/p7zip`); the folder of another 7-Zip
//! given by `NC_TEST_7Z` (7-Zip 26's own build, the interface without the virtual destructor) is preferred.
//! One interface while a set of libraries is alive (the first library of a search with none alive sets
//! it, review A8): the tests, whose sets live together, are run once with each library.

use super::*;

/// The folder the tests take their library from: `NC_TEST_7Z`'s, else the first of far2l's with one.
pub(crate) fn test_folder() -> PathBuf {
    if let Some(folder) = std::env::var_os("NC_TEST_7Z") {
        return PathBuf::from(folder);
    }
    (system::system_folders())
        .find(|folder| folder.join("7z.so").is_file())
        .expect("7z.so is installed here (p7zip-full)")
}

#[test]
fn the_preferred_library_is_found_and_its_formats_read() {
    let folder = test_folder();
    let empty = tempfile::tempdir().unwrap();
    let libraries = find(Some(&folder), empty.path());
    assert!(!libraries.loaded.is_empty(), "{folder:?}");
    assert_eq!(libraries.folder.as_deref(), Some(folder.as_path()));
    let named = |name: &str| {
        (libraries.formats.iter())
            .find(|found| found.format.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let seven = &named("7z").format;
    assert_eq!(seven.extensions, ["7z"]);
    assert!(seven.updatable);
    assert_eq!(seven.signatures, [b"7z\xBC\xAF\x27\x1C".to_vec()]);
    assert!(named("zip").format.updatable);
    let ids: Vec<&Vec<u8>> = (libraries.formats.iter())
        .map(|found| &found.format.class_id)
        .collect();
    assert!(
        ids.windows(2).all(|pair| pair[0] < pair[1]),
        "sorted and once each"
    );
}

/// The interface told by the library: 7-Zip 23+ answers `kInterfaceType` 0 (no virtual destructor),
/// p7zip has no `GetModuleProp` (with it); the first library loaded sets it for the process.
#[test]
fn the_interface_is_the_librarys() {
    let folder = test_folder();
    let libraries = find(Some(&folder), tempfile::tempdir().unwrap().path());
    let module_prop = libraries.loaded[0].module_prop;
    let destructor =
        super::super::super::com::VIRTUAL_DESTRUCTOR.load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(destructor, module_prop.is_none(), "{folder:?}");
    if module_prop.is_some() {
        assert!(libraries.loaded[0].version >> 16 >= 23, "7-Zip 23+");
    }
}

/// Review of the Linux implementation A8: the first library of a search sets the interface, one of the
/// other kind is let go; with no set of libraries alive a new search may choose the other kind.
#[test]
fn the_first_library_of_a_search_sets_the_interface() {
    let mut agreed = None;
    assert!(agree(&mut agreed, true), "the first sets it");
    assert!(agree(&mut agreed, true));
    assert!(!agree(&mut agreed, false), "the other kind let go");
    let mut fresh = None;
    assert!(
        agree(&mut fresh, false),
        "a new search after the last set went"
    );
}

/// A library in the plugin's folder is taken before the system's; a `*.so` there that is no 7-Zip
/// library, or not named so, is let go.
#[test]
fn the_plugin_folder_comes_before_the_systems() {
    let own = tempfile::tempdir().unwrap();
    std::fs::copy(test_folder().join("7z.so"), own.path().join("my7z.so")).unwrap();
    std::fs::write(own.path().join("other7z.so"), "not a library").unwrap();
    std::fs::write(own.path().join("note.so"), "not named so").unwrap();
    let libraries = find(None, own.path());
    assert_eq!(libraries.loaded.len(), 1);
    assert_eq!(libraries.loaded[0].path, own.path().join("my7z.so"));
    assert_eq!(libraries.folder.as_deref(), Some(own.path()));
}
