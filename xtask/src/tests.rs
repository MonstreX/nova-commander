//! The packaging task on a made-up workspace and build (no cargo run): what is laid out, what goes, what
//! stays, and what stops it.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// A folder of its own under the system's temporary folder, removed with this.
pub(crate) struct Temp(pub(crate) PathBuf);

impl Temp {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "xtask-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        );
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn library(name: &str) -> String {
    format!(
        "{}{name}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    )
}

fn exe() -> String {
    format!("nova-commander{}", std::env::consts::EXE_SUFFIX)
}

const REAL: &str = r#"{"name": "real", "version": "1", "api": 2, "library": "real_lib"}"#;
const PROBE: &str =
    r#"{"name": "probe", "version": "1", "api": 2, "library": "probe", "test": true}"#;

/// A workspace with a plugin `real` and the test plugin `probe`, both built; and a folder packaged
/// before: a file left in `real`, the probe, and a plugin from elsewhere.
fn workspace() -> (Temp, PathBuf, PathBuf, PathBuf) {
    let temp = Temp::new();
    let root = temp.0.join("root");
    let built = temp.0.join("built");
    let folder = temp.0.join("portable");
    write(&root.join("plugins").join("real").join("plugin.json"), REAL);
    write(
        &root.join("plugins").join("probe").join("plugin.json"),
        PROBE,
    );
    write(&root.join("plugins").join("notes.txt"), "not a plugin");
    write(&root.join("LICENSE"), "the licence");
    write(&root.join("THIRD-PARTY-NOTICES.md"), "the notices");
    // The program's version in its help (a dependency's `version` after it is not the program's).
    write(
        &root.join("Cargo.toml"),
        "[package]\nname = \"nova-commander\"\nversion = \"9.8.7-beta.1\"\n\n[dependencies]\n\
         semver = { version = \"1\" }\n",
    );
    let schemes = root.join("assets").join("colorer").join("hrc");
    write(&schemes.join("catalog.xml"), "the catalog");
    write(&schemes.join("base").join("c.hrc"), "c's scheme");
    write(&folder.join("hrc").join("base").join("c.hrc"), "an old c");
    write(&folder.join("hrc").join("mine.hrc"), "the user's");
    write(
        &root.join("src").join("main.rs"),
        "const T: Msg = msg!(Title, \"Nova\");",
    );
    write(
        &root.join("assets").join("lang").join("NovaRus.lng"),
        ".Language=Russian,Russian\nTitle=\"Нова\"\n",
    );
    write(
        &root
            .join("assets")
            .join("linux")
            .join("install-desktop-entry.sh"),
        "#!/bin/sh\n",
    );
    write(
        &root.join("assets").join("icon").join("nova-commander.png"),
        "the icon",
    );
    std::fs::create_dir_all(root.join("plugins").join("unfinished")).unwrap();
    write(&built.join(exe()), "the program");
    write(&built.join(library("real_lib")), "real's code");
    write(&built.join(library("probe")), "probe's code");
    let packaged = folder.join("plugins");
    write(&packaged.join("real").join("stale.txt"), "old");
    write(&packaged.join("probe").join("plugin.json"), PROBE);
    write(&packaged.join("foreign").join("keep.txt"), "theirs");
    (temp, root, built, folder)
}

#[test]
fn the_package_lists_only_the_files_it_wrote() {
    let (_temp, root, built, folder) = workspace();
    write(&folder.join("settings").join("settings.json"), "the user's");
    package(&root, &built, &folder, Plugins::Real).unwrap();
    let list = read(&folder.join(MANIFEST));
    let names: Vec<&str> = list.lines().collect();
    for written in [
        exe().as_str(),
        "LICENSE",
        "THIRD-PARTY-NOTICES.md",
        "NovaEng.lng",
        "plugins/real/plugin.json",
        MANIFEST,
    ] {
        assert!(names.contains(&written), "{written} in {names:?}");
    }
    let real = format!("plugins/real/{}", library("real_lib"));
    assert!(names.contains(&real.as_str()), "{names:?}");
    for theirs in [
        "settings/settings.json",
        "plugins/foreign/keep.txt",
        "plugins/real/stale.txt",
    ] {
        assert!(!names.contains(&theirs), "{theirs} not the package's");
    }
    assert!(names.iter().all(|name| !name.contains('\\')), "{names:?}");
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn the_package_lists_its_languages_help_schemes_and_plugins_files_too() {
    let (_temp, root, built, folder) = workspace();
    write(
        &root.join("assets").join("help").join("NovaEng.hlf"),
        "help\n",
    );
    let real = root.join("plugins").join("real");
    write(
        &real.join("src").join("lib.rs"),
        "const T: Msg = msg!(RealTitle, \"Real\");",
    );
    write(
        &real.join("lang").join("RealRus.lng"),
        ".Language=Russian,Russian\nRealTitle=\"Настоящий\"\n",
    );
    write(&real.join("help").join("RealEng.hlf"), "help\n");
    package(&root, &built, &folder, Plugins::Real).unwrap();
    let list = read(&folder.join(MANIFEST));
    let names: Vec<&str> = list.lines().collect();
    for written in [
        "NovaRus.lng",
        "NovaEng.hlf",
        "hrc/catalog.xml",
        "hrc/base/c.hrc",
        "plugins/real/RealEng.lng",
        "plugins/real/RealRus.lng",
        "plugins/real/RealEng.hlf",
    ] {
        assert!(names.contains(&written), "{written} in {names:?}");
    }
    let probe = format!("plugins/probe/{}", library("probe"));
    for not_written in ["hrc/mine.hrc", "plugins/probe/plugin.json", &probe] {
        assert!(!names.contains(&not_written), "{not_written} in {names:?}");
    }
}

/// FAR's help shows its version under the contents' title (`M4_MACRO_GET(FULLVERSION)`): the program's
/// version and architecture put in the laid out file's mark.
#[test]
fn the_help_gets_the_programs_version_in_its_mark() {
    let (_temp, root, built, folder) = workspace();
    write(
        &root.join("assets").join("help").join("NovaEng.hlf"),
        "@Contents\n$^#Nova Commander#\n$^#<%VERSION%>#\n",
    );
    package(&root, &built, &folder, Plugins::Real).unwrap();
    let architecture = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "ARM64",
        other => other,
    };
    assert_eq!(
        read(&folder.join("NovaEng.hlf")),
        format!("@Contents\n$^#Nova Commander#\n$^#9.8.7-beta.1 {architecture}#\n")
    );
    write(&root.join("Cargo.toml"), "[workspace]\nversion = \"1\"\n");
    let error = package(&root, &built, &folder, Plugins::Real).unwrap_err();
    assert!(error.contains("no [package] version"), "{error}");
}

#[test]
fn the_builds_own_folder_lists_its_program_left_in_place() {
    let (_temp, root, built, _folder) = workspace();
    package(&root, &built, &built, Plugins::Real).unwrap();
    let list = read(&built.join(MANIFEST));
    assert!(list.lines().any(|name| name == exe()), "{list}");
}

#[test]
fn a_packaging_that_failed_lists_nothing_in_the_next_one() {
    let (_temp, root, built, folder) = workspace();
    let schemes = root.join("assets").join("colorer").join("hrc");
    write(&schemes.join("extra.hrc"), "a scheme the repository drops");
    let languages = root.join("assets").join("lang");
    let away = root.join("assets").join("lang-away");
    std::fs::rename(&languages, &away).unwrap();
    assert!(package(&root, &built, &folder, Plugins::Real).is_err());
    std::fs::rename(&away, &languages).unwrap();
    std::fs::remove_file(schemes.join("extra.hrc")).unwrap();
    package(&root, &built, &folder, Plugins::Real).unwrap();
    let list = read(&folder.join(MANIFEST));
    assert!(
        !list.lines().any(|name| name == "hrc/extra.hrc"),
        "the failed packaging's file is not this one's: {list}"
    );
    assert!(list.lines().any(|name| name == "hrc/catalog.xml"), "{list}");
}

#[test]
fn the_program_and_its_plugins_are_laid_out_without_the_test_ones() {
    let (_temp, root, built, folder) = workspace();
    package(&root, &built, &folder, Plugins::Real).unwrap();
    assert_eq!(read(&folder.join(exe())), "the program");
    assert_eq!(
        read(&folder.join("LICENSE")),
        "the licence",
        "MIT asks it to go along"
    );
    assert_eq!(
        read(&folder.join("THIRD-PARTY-NOTICES.md")),
        "the notices",
        "Far Manager's BSD licence asks it"
    );
    let plugins = folder.join("plugins");
    assert_eq!(read(&plugins.join("real").join("plugin.json")), REAL);
    assert_eq!(
        read(&plugins.join("real").join(library("real_lib"))),
        "real's code",
        "the manifest's library, by its name"
    );
    assert!(
        !plugins.join("real").join("stale.txt").exists(),
        "laid out anew"
    );
    assert!(
        !plugins.join("probe").exists(),
        "an earlier test plugin goes"
    );
    assert_eq!(read(&plugins.join("foreign").join("keep.txt")), "theirs");
    assert!(
        !plugins.join("unfinished").exists(),
        "no manifest, no plugin"
    );
    assert!(!plugins.join("notes.txt").exists());
    let schemes = folder.join("hrc");
    assert_eq!(
        read(&schemes.join("catalog.xml")),
        "the catalog",
        "Colorer's schemes beside it"
    );
    assert_eq!(
        read(&schemes.join("base").join("c.hrc")),
        "c's scheme",
        "written over"
    );
    assert_eq!(
        read(&schemes.join("mine.hrc")),
        "the user's",
        "the user's own kept"
    );
}

#[test]
fn the_language_files_lie_beside_the_program_english_made_from_the_code() {
    let (_temp, root, built, folder) = workspace();
    package(&root, &built, &folder, Plugins::Real).unwrap();
    assert!(
        read(&folder.join("NovaEng.lng")).ends_with("Title=\"Nova\"\n"),
        "English made from the code"
    );
    assert!(read(&folder.join("NovaRus.lng")).contains("Нова"));
}

#[test]
fn a_plugins_language_files_lie_beside_its_library_english_made_from_its_code() {
    let (_temp, root, built, folder) = workspace();
    let real = root.join("plugins").join("real");
    write(
        &real.join("src").join("lib.rs"),
        "const T: Msg = msg!(RealTitle, \"Real\");",
    );
    write(
        &real.join("lang").join("RealRus.lng"),
        ".Language=Russian,Russian\nRealTitle=\"Настоящий\"\n",
    );
    write(&real.join("lang").join("notes.txt"), "not a language");
    package(&root, &built, &folder, Plugins::Real).unwrap();
    let place = folder.join("plugins").join("real");
    let english = read(&place.join("RealEng.lng"));
    assert!(english.ends_with("RealTitle=\"Real\"\n"), "{english}");
    assert!(english.contains("`RealEng.lng.custom`"), "{english}");
    assert!(read(&place.join("RealRus.lng")).contains("Настоящий"));
    assert!(!place.join("notes.txt").exists());
}

#[test]
fn the_test_plugins_come_when_asked() {
    let (_temp, root, built, folder) = workspace();
    package(&root, &built, &folder, Plugins::WithTests).unwrap();
    let probe = folder.join("plugins").join("probe");
    assert_eq!(read(&probe.join("plugin.json")), PROBE);
    assert_eq!(read(&probe.join(library("probe"))), "probe's code");
    assert_eq!(
        read(
            &folder
                .join("plugins")
                .join("real")
                .join(library("real_lib"))
        ),
        "real's code"
    );
}

#[test]
fn a_plugin_of_other_systems_is_left_out_and_one_of_this_system_laid_out() {
    let (_temp, root, built, folder) = workspace();
    let elsewhere =
        r#"{"name": "elsewhere", "api": 2, "library": "elsewhere", "systems": ["no-such"]}"#;
    let here = format!(
        r#"{{"name": "here", "api": 2, "library": "here", "systems": ["no-such", "{}"]}}"#,
        std::env::consts::OS
    );
    write(
        &root.join("plugins").join("elsewhere").join("plugin.json"),
        elsewhere,
    );
    write(
        &root.join("plugins").join("here").join("plugin.json"),
        &here,
    );
    write(&built.join(library("here")), "here's code");
    write(
        &folder.join("plugins").join("elsewhere").join("old.txt"),
        "old",
    );
    package(&root, &built, &folder, Plugins::WithTests).unwrap();
    let plugins = folder.join("plugins");
    assert!(
        !plugins.join("elsewhere").exists(),
        "not built for this system; an earlier one goes"
    );
    assert_eq!(
        read(&plugins.join("here").join(library("here"))),
        "here's code"
    );
    assert_eq!(
        read(&plugins.join("real").join(library("real_lib"))),
        "real's code",
        "no systems named: every one"
    );
}

#[test]
fn where_no_plugin_loads_none_is_laid_out_and_earlier_ones_go() {
    let (_temp, root, built, folder) = workspace();
    package(&root, &built, &folder, Plugins::None).unwrap();
    assert_eq!(read(&folder.join(exe())), "the program");
    let plugins = folder.join("plugins");
    assert!(
        !plugins.join("real").exists(),
        "an earlier packaging's goes"
    );
    assert!(!plugins.join("probe").exists());
    assert_eq!(read(&plugins.join("foreign").join("keep.txt")), "theirs");
}

#[test]
fn the_builds_own_folder_gets_its_plugins_and_keeps_its_program() {
    let (_temp, root, built, _folder) = workspace();
    write(
        &built.join("plugins").join("real").join("plugin.json"),
        r#"{"name": "real", "api": 1, "library": "real_lib"}"#,
    );
    package(&root, &built, &built, Plugins::Real).unwrap();
    assert_eq!(
        read(&built.join(exe())),
        "the program",
        "not copied onto itself"
    );
    let real = built.join("plugins").join("real");
    assert_eq!(
        read(&real.join("plugin.json")),
        REAL,
        "an old manifest replaced"
    );
    assert_eq!(read(&real.join(library("real_lib"))), "real's code");
}

#[test]
fn a_new_folder_is_made() {
    let (_temp, root, built, folder) = workspace();
    let fresh = folder.join("deeper").join("still");
    package(&root, &built, &fresh, Plugins::Real).unwrap();
    assert!(fresh.join(exe()).is_file());
    assert!(
        fresh
            .join("plugins")
            .join("real")
            .join("plugin.json")
            .is_file()
    );
}

#[test]
fn what_is_not_built_stops_it_saying_which() {
    let (_temp, root, built, folder) = workspace();
    std::fs::remove_file(built.join(library("real_lib"))).unwrap();
    let error = package(&root, &built, &folder, Plugins::Real).unwrap_err();
    assert!(error.contains(&library("real_lib")), "{error}");
    std::fs::remove_file(built.join(exe())).unwrap();
    let error = package(&root, &built, &folder, Plugins::Real).unwrap_err();
    assert!(error.contains(&exe()), "{error}");
}

#[test]
fn a_library_not_named_plainly_stops_it() {
    for manifest in [
        r#"{"name": "real", "library": "..\\evil"}"#,
        r#"{"name": "real", "library": "a/b"}"#,
        r#"{"name": "real", "library": ""}"#,
        r#"{"name": "real", "library": 5}"#,
        r#"{"name": "real"}"#,
    ] {
        let (temp, root, built, folder) = workspace();
        write(
            &root.join("plugins").join("real").join("plugin.json"),
            manifest,
        );
        let error = package(&root, &built, &folder, Plugins::Real).unwrap_err();
        assert!(
            error.ends_with("no library named plainly"),
            "{manifest}: {error}"
        );
        assert!(
            !temp.0.join("evil").exists() && !folder.join("evil").exists(),
            "nothing outside"
        );
    }
}

/// The archive takes what was laid out under the folder's name, not the user's settings beside it nor
/// a plugin of another's left there (review of the Linux implementation E16); it lies beside the folder.
#[test]
fn the_archive_holds_what_was_laid_out_only() {
    let (_temp, root, built, folder) = workspace();
    let laid_out = package(&root, &built, &folder, Plugins::Real).unwrap();
    assert_eq!(laid_out, ["real"]);
    write(&folder.join("settings").join("settings.json"), "{}");
    write(
        &folder.join("plugins").join("foreign").join("plugin.json"),
        "{}",
    );
    let (parent, name, entries) = archive_entries(&folder, &laid_out).unwrap();
    assert_eq!(
        (parent.as_path(), name.as_str()),
        (folder.parent().unwrap(), "portable")
    );
    let mut expected = vec![
        // The updater reads it from the package (ADR-0036).
        format!("portable/{MANIFEST}"),
        "portable/LICENSE".to_string(),
        "portable/THIRD-PARTY-NOTICES.md".to_string(),
        "portable/hrc".to_string(),
        "portable/NovaEng.lng".to_string(),
        "portable/NovaRus.lng".to_string(),
        format!("portable/{}", exe()),
    ];
    // Linux's desktop entry script and its icon (the alpha.4 archive came without them at first).
    if cfg!(target_os = "linux") {
        expected.push("portable/install-desktop-entry.sh".to_string());
        expected.push("portable/nova-commander.png".to_string());
    }
    expected.push("portable/plugins/real".to_string());
    assert_eq!(entries, expected);
    #[cfg(unix)]
    writable_by_all(&folder.join(exe()));
    archive(&folder, &laid_out).unwrap();
    let listed = Command::new("tar")
        .args(["-tzf"])
        .arg(folder.with_file_name("portable.tar.gz"))
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&listed.stdout);
    assert!(
        listed.lines().any(|line| line.ends_with(&exe())),
        "{listed}"
    );
    assert!(listed.contains("plugins/real/plugin.json"), "{listed}");
    assert!(!listed.contains("settings"), "{listed}");
    assert!(!listed.contains("foreign"), "{listed}");
    if cfg!(unix) {
        let owners = Command::new("tar")
            .args(["-tvzf"])
            .arg(folder.with_file_name("portable.tar.gz"))
            .arg("--numeric-owner")
            .output()
            .unwrap();
        let owners = String::from_utf8_lossy(&owners.stdout);
        assert!(
            owners.lines().all(|line| line.contains(" 0/0 ")),
            "{owners}"
        );
        // A file writable by all (WSL's /mnt makes every file so) is the owner's alone to write.
        let modes = |line: &str| line.chars().take(10).collect::<Vec<char>>();
        assert!(
            owners
                .lines()
                .all(|line| modes(line)[5] != 'w' && modes(line)[8] != 'w'),
            "{owners}"
        );
    }
}

/// Before archiving on Unix, the program made writable by all, as a build from WSL's /mnt lays it out.
#[cfg(unix)]
fn writable_by_all(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o777)).unwrap();
}

#[test]
fn a_broken_manifest_stops_it() {
    let (_temp, root, built, folder) = workspace();
    write(&root.join("plugins").join("real").join("plugin.json"), "{");
    let error = package(&root, &built, &folder, Plugins::Real).unwrap_err();
    assert!(error.contains("plugin.json"), "{error}");
}

#[test]
fn a_task_is_named_with_its_folder() {
    let args = |args: &[&str]| run(&args.iter().map(ToString::to_string).collect::<Vec<_>>());
    let usage = "usage: package <folder> [--release] [--test-plugins] [--archive]";
    assert_eq!(args(&[]).unwrap_err(), usage);
    assert_eq!(args(&["package"]).unwrap_err(), usage);
    assert_eq!(
        args(&["build", "out"]).unwrap_err(),
        r#"unknown task "build""#
    );
}
