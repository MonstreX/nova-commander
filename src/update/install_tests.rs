use super::*;

fn write(root: &Path, inner: &str, text: &str) {
    let path = root.join(inner);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn read(root: &Path, inner: &str) -> Option<String> {
    fs::read_to_string(root.join(inner)).ok()
}

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|name| name.split('/').collect()).collect()
}

/// A program's folder with its files and the user's settings, and a package staged beside it.
fn program_and_package() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let program = temp.path().join("program");
    write(&program, "nova-commander.exe", "old program");
    write(&program, "plugins/a/a.dll", "old plugin");
    write(
        &program,
        "plugins/gone/gone.dll",
        "a plugin the new package has not",
    );
    write(&program, "settings/settings.json", "the user's");
    let staged = temp.path().join("staged");
    write(&staged, "nova-commander.exe", "new program");
    write(&staged, "plugins/a/a.dll", "new plugin");
    write(&staged, "plugins/b/b.dll", "a new plugin");
    (temp, program, staged)
}

#[test]
fn the_new_files_take_the_old_ones_places_which_the_next_start_removes() {
    let (_temp, program, staged) = program_and_package();
    let files = paths(&["nova-commander.exe", "plugins/a/a.dll", "plugins/b/b.dll"]);
    put_in_place(&program, &staged, &files).unwrap();

    assert_eq!(read(&program, "nova-commander.exe").unwrap(), "new program");
    assert_eq!(read(&program, "plugins/a/a.dll").unwrap(), "new plugin");
    assert_eq!(read(&program, "plugins/b/b.dll").unwrap(), "a new plugin");
    assert_eq!(
        read(&program, "settings/settings.json").unwrap(),
        "the user's"
    );
    assert!(
        program.join("plugins/gone/gone.dll").exists(),
        "left as it is"
    );
    assert_eq!(
        read(&program, "nova-commander.exe.nc-old").unwrap(),
        "old program",
        "renamed, as a running one can be"
    );
    let list = read(&program, ".nc-update/old.txt").unwrap();
    assert_eq!(list.lines().count(), 2, "{list}");

    clear_leftovers(&program);
    assert!(!program.join("nova-commander.exe.nc-old").exists());
    assert!(!program.join("plugins/a/a.dll.nc-old").exists());
    assert!(!program.join(FOLDER).exists(), "the updater's folder gone");
    assert_eq!(read(&program, "nova-commander.exe").unwrap(), "new program");
    assert_eq!(
        read(&program, "settings/settings.json").unwrap(),
        "the user's"
    );
}

#[test]
fn a_failure_on_the_way_puts_every_file_back_as_it_was() {
    let (_temp, program, staged) = program_and_package();
    // The third file is not in the package: putting it fails after two were put in place.
    let files = paths(&[
        "nova-commander.exe",
        "plugins/b/b.dll",
        "plugins/missing.dll",
        "plugins/a/a.dll",
    ]);
    let error = put_in_place(&program, &staged, &files).unwrap_err();
    assert!(error.to_string().contains("missing.dll"), "{error}");

    assert_eq!(read(&program, "nova-commander.exe").unwrap(), "old program");
    assert_eq!(read(&program, "plugins/a/a.dll").unwrap(), "old plugin");
    assert!(
        !program.join("plugins/b/b.dll").exists(),
        "the new one removed"
    );
    assert!(!program.join("nova-commander.exe.nc-old").exists());
    assert!(
        !program.join("plugins/b").exists(),
        "the folder made for the new plugin removed"
    );
    // The names kept before the renames name nothing now: the next start removes no file.
    clear_leftovers(&program);
    assert_eq!(read(&program, "nova-commander.exe").unwrap(), "old program");
    assert_eq!(read(&program, "plugins/a/a.dll").unwrap(), "old plugin");
    assert!(!program.join(FOLDER).exists());
}

#[test]
fn an_old_name_that_cannot_be_freed_takes_a_number() {
    let (_temp, program, staged) = program_and_package();
    // A folder in the way stands for a file a running program holds.
    write(&program, "nova-commander.exe.nc-old/held", "x");
    put_in_place(&program, &staged, &paths(&["nova-commander.exe"])).unwrap();
    assert_eq!(
        read(&program, "nova-commander.exe.nc-old1").unwrap(),
        "old program"
    );
    assert!(program.join("nova-commander.exe.nc-old/held").exists());
}

#[test]
fn a_file_the_old_package_listed_and_the_new_one_has_not_goes() {
    let (_temp, program, staged) = program_and_package();
    write(
        &program,
        MANIFEST,
        "nova-commander.exe\nplugins/a/a.dll\nplugins/gone/gone.dll\n../outside\n.nc-update/old.txt\nsettings\n",
    );
    write(&staged, MANIFEST, "nova-commander.exe\nplugins/a/a.dll\n");
    let files = paths(&["nova-commander.exe", "plugins/a/a.dll", MANIFEST]);
    put_in_place(&program, &staged, &files).unwrap();
    assert!(!program.join("plugins/gone/gone.dll").exists());
    assert_eq!(
        read(&program, "plugins/gone/gone.dll.nc-old").unwrap(),
        "a plugin the new package has not"
    );
    assert_eq!(
        read(&program, MANIFEST).unwrap(),
        "nova-commander.exe\nplugins/a/a.dll\n"
    );
    clear_leftovers(&program);
    assert!(
        !program.join("plugins/gone").exists(),
        "its emptied folder too"
    );
    assert!(program.join("plugins/a/a.dll").exists());
    assert_eq!(
        read(&program, "settings/settings.json").unwrap(),
        "the user's",
        "never the user's files"
    );
}

#[test]
fn a_failure_puts_a_dropped_file_back_too() {
    let (_temp, program, staged) = program_and_package();
    write(&program, MANIFEST, "plugins/gone/gone.dll\n");
    let files = paths(&["nova-commander.exe", "plugins/missing.dll"]);
    assert!(put_in_place(&program, &staged, &files).is_err());
    assert!(program.join("plugins/gone/gone.dll").exists());
    assert_eq!(read(&program, "nova-commander.exe").unwrap(), "old program");
}

#[test]
fn an_old_name_still_there_from_an_update_before_is_taken_over() {
    let (_temp, program, staged) = program_and_package();
    write(&program, "nova-commander.exe.nc-old", "the one before");
    put_in_place(&program, &staged, &paths(&["nova-commander.exe"])).unwrap();
    assert_eq!(
        read(&program, "nova-commander.exe.nc-old").unwrap(),
        "old program"
    );
}

#[test]
fn only_old_files_below_the_program_are_removed_and_old_work_folders() {
    let temp = tempfile::tempdir().unwrap();
    let program = temp.path().join("program");
    write(temp.path(), "outside.nc-old", "not the program's");
    write(&program, "settings/settings.json", "the user's");
    write(&program, "a.dll.nc-old", "old");
    write(
        &program,
        ".nc-update/old.txt",
        "../outside.nc-old\nsettings/settings.json\na.dll.nc-old\n",
    );
    write(
        &program,
        ".nc-update/stage-1/package.zip",
        "an update that never ended",
    );

    clear(&program, Duration::from_secs(3600));
    assert!(!program.join("a.dll.nc-old").exists());
    assert!(
        temp.path().join("outside.nc-old").exists(),
        "outside the program"
    );
    assert!(
        program.join("settings/settings.json").exists(),
        "no old file's name"
    );
    assert!(!program.join(FOLDER).join(OLD_LIST).exists());
    assert!(
        program.join(".nc-update/stage-1").exists(),
        "a work folder of now stays"
    );

    clear(&program, Duration::ZERO);
    assert!(!program.join(FOLDER).exists());
}

#[test]
fn a_dropped_name_never_leaves_the_program_nor_takes_the_updaters_folder() {
    let (temp, program, staged) = program_and_package();
    write(temp.path(), "outside", "not the program's");
    // An earlier update's old file a running program still holds (a folder stands for it), listed.
    write(&program, "held.dll.nc-old/in-use", "x");
    write(&program, ".nc-update/old.txt", "held.dll.nc-old\n");
    write(
        &program,
        MANIFEST,
        "../outside\n.nc-update/old.txt\nplugins\\gone\\gone.dll\nplugins/gone/gone.dll::$DATA\n",
    );
    put_in_place(&program, &staged, &paths(&["nova-commander.exe"])).unwrap();

    assert_eq!(
        fs::read_to_string(temp.path().join("outside")).unwrap(),
        "not the program's"
    );
    assert_eq!(
        read(&program, "plugins/gone/gone.dll").unwrap(),
        "a plugin the new package has not",
        "a name with `\\` or `:` is no plain path"
    );
    assert!(!program.join("plugins/gone/gone.dll.nc-old").exists());
    let list = read(&program, ".nc-update/old.txt").unwrap();
    let names: Vec<&str> = list.lines().collect();
    assert_eq!(
        names,
        ["held.dll.nc-old", "nova-commander.exe.nc-old"],
        "added to the earlier list, the list itself never renamed"
    );
}

#[test]
fn an_old_file_that_cannot_be_removed_yet_stays_listed_for_a_later_start() {
    let temp = tempfile::tempdir().unwrap();
    let program = temp.path().join("program");
    // A folder in the way stands for a file a running program holds: it cannot be removed as a file.
    write(&program, "held.dll.nc-old/in-use", "x");
    write(&program, "a.dll.nc-old", "old");
    write(
        &program,
        ".nc-update/old.txt",
        "held.dll.nc-old\n\na.dll.nc-old\n",
    );
    write(&program, ".nc-update/other/kept.txt", "not a work folder");

    clear(&program, Duration::ZERO);
    assert!(!program.join("a.dll.nc-old").exists());
    assert!(program.join("held.dll.nc-old/in-use").exists());
    assert_eq!(
        read(&program, ".nc-update/old.txt").unwrap(),
        "held.dll.nc-old\n",
        "kept for a later start"
    );
    assert!(
        program.join(".nc-update/other/kept.txt").exists(),
        "only work folders go"
    );

    // The program holding it has ended.
    fs::remove_dir_all(program.join("held.dll.nc-old")).unwrap();
    clear(&program, Duration::ZERO);
    assert!(!program.join(FOLDER).join(OLD_LIST).exists());
}

#[test]
fn a_work_folder_of_today_is_left_at_the_start() {
    let temp = tempfile::tempdir().unwrap();
    let program = temp.path().join("program");
    write(
        &program,
        ".nc-update/stage-1-2/package.zip",
        "an update running",
    );
    clear_leftovers(&program);
    assert!(program.join(".nc-update/stage-1-2/package.zip").exists());
}

#[test]
fn a_failure_removes_every_folder_made_and_puts_the_failing_files_old_one_back() {
    let (_temp, program, staged) = program_and_package();
    write(&staged, "plugins/c/sub/one.dll", "one");
    write(&staged, "plugins/c/sub/two.dll", "two");
    // a.dll is not staged: its old one is renamed away, then no new one comes.
    fs::remove_file(staged.join("plugins/a/a.dll")).unwrap();
    let files = paths(&[
        "plugins/c/sub/one.dll",
        "plugins/c/sub/two.dll",
        "plugins/a/a.dll",
    ]);
    let error = put_in_place(&program, &staged, &files).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound, "{error}");
    assert!(error.to_string().contains("a.dll"), "{error}");
    assert!(!error.to_string().contains("Not put back"), "{error}");
    assert!(
        !program.join("plugins/c").exists(),
        "both folders made removed"
    );
    assert_eq!(read(&program, "plugins/a/a.dll").unwrap(), "old plugin");
    assert!(!program.join("plugins/a/a.dll.nc-old").exists());
}

#[test]
fn a_new_file_in_new_folders_is_put_in_place() {
    let (_temp, program, staged) = program_and_package();
    write(&staged, "plugins/c/sub/one.dll", "one");
    put_in_place(&program, &staged, &paths(&["plugins/c/sub/one.dll"])).unwrap();
    assert_eq!(read(&program, "plugins/c/sub/one.dll").unwrap(), "one");
}

#[test]
fn a_file_the_undoing_cannot_put_back_is_named() {
    let (_temp, program, staged) = program_and_package();
    write(&program, "lang/NovaRus.lng", "old texts");
    // Folders staged where a file was and where none was: removing them as files fails.
    write(&staged, "lang/NovaRus.lng/inner", "a folder");
    write(&staged, "plugins/fresh/inner", "a folder");
    let files = paths(&["lang/NovaRus.lng", "plugins/fresh", "plugins/missing.dll"]);
    let error = put_in_place(&program, &staged, &files)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Not put back as they were: "), "{error}");
    assert!(error.contains("NovaRus.lng"), "{error}");
    assert!(error.contains("fresh"), "{error}");
    assert_eq!(
        read(&program, "lang/NovaRus.lng.nc-old").unwrap(),
        "old texts",
        "the old one kept under its old name"
    );
}
