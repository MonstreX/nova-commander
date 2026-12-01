//! The plugin's library as its manifest names it, by the system's name for it (`custom.dll`,
//! `libcustom.so`), and a library that is no plugin.

use super::*;

/// A library of the system's that exports no plugin entry.
fn a_system_library() -> PathBuf {
    if cfg!(windows) {
        platform::process::system_folder()
            .join("System32")
            .join("version.dll")
    } else {
        PathBuf::from("/lib/x86_64-linux-gnu/libm.so.6")
    }
}

#[test]
fn a_library_without_the_entry_is_not_a_plugin() {
    let temp = tempfile::tempdir().unwrap();
    let place = temp.path().join("other");
    std::fs::create_dir(&place).unwrap();
    let manifest = r#"{"name": "other", "version": "1", "api": 14, "library": "other"}"#;
    std::fs::write(place.join("plugin.json"), manifest).unwrap();
    let library = platform::libraries::file_name("other");
    std::fs::copy(a_system_library(), place.join(library)).unwrap();
    let host = load(temp.path(), &|_| true);
    assert_eq!(
        host.failures[0].reason,
        "The library exports no nc_plugin_entry"
    );
}

#[test]
fn the_library_is_the_manifests_and_the_plugin_goes_by_its_name() {
    let temp = tempfile::tempdir().unwrap();
    let place = temp.path().join("folder-x");
    std::fs::create_dir(&place).unwrap();
    let manifest = r#"{"name": "named", "version": "1", "api": 14, "library": "custom"}"#;
    std::fs::write(place.join("plugin.json"), manifest).unwrap();
    let library = platform::libraries::file_name("custom");
    std::fs::copy(probe_library(), place.join(library)).unwrap();
    let host = load(temp.path(), &|_| true);
    assert!(host.failures.is_empty(), "{:?}", host.failures);
    assert_eq!(host.plugins[0].name, "named");
    host.run_command(0, 1, 0, 0);
    assert_eq!(
        next_failure(&host).0,
        "named",
        "not its folder's or library's"
    );
}
