use super::*;
use crate::update::release::Asset;

fn release(size: u64, sum: Option<&str>) -> Release {
    Release {
        version: semver::Version::new(9, 0, 0),
        notes: String::new(),
        published: None,
        package: Asset {
            name: "nova-commander-9.0.0-windows-x64.zip".to_string(),
            size,
            url: "https://example.invalid/p.zip".to_string(),
            sha256: sum.map(str::to_string),
        },
    }
}

#[test]
fn a_release_that_can_be_installed_has_every_item_met_and_leaves_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let checks = checks(&release(15_960_994, Some("ab")), Ok(temp.path()));
    assert_eq!(checks.len(), 4, "{checks:?}");
    assert!(all_met(&checks), "{checks:?}");
    assert_eq!(
        checks[0].text,
        "Package for this system: nova-commander-9.0.0-windows-x64.zip (15.2 MB)"
    );
    assert!(checks[1].text.starts_with("Checksum (SHA-256): given"));
    assert!(checks[2].text.contains(&temp.path().display().to_string()));
    assert!(
        checks[3].text.contains("about 60.8 MB needed"),
        "{}",
        checks[3].text
    );
    let left: Vec<_> = fs::read_dir(temp.path()).unwrap().collect();
    assert!(
        left.is_empty(),
        "the probe and the work folder removed: {left:?}"
    );
}

#[test]
fn a_work_folder_already_there_is_kept_by_the_probe() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join(install::FOLDER);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("old.txt"), "an earlier update's list").unwrap();
    assert!(all_met(&checks(&release(1, Some("ab")), Ok(temp.path()))));
    let left: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["old.txt"], "only the probe gone");
}

#[test]
fn a_release_without_a_checksum_is_not_offered_and_says_why() {
    let temp = tempfile::tempdir().unwrap();
    let checks = checks(&release(1024, None), Ok(temp.path()));
    assert!(!all_met(&checks));
    assert!(!checks[1].met);
    assert!(
        checks[1].text.contains("cannot be checked"),
        "{}",
        checks[1].text
    );
}

#[test]
fn a_folder_that_cannot_be_written_is_told_with_its_path_and_what_to_do() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("a file");
    fs::write(&file, "not a folder").unwrap();
    let checks = checks(&release(1024, Some("ab")), Ok(&file));
    assert!(!checks[2].met);
    assert!(checks[2].text.contains("a file"), "{}", checks[2].text);
    assert!(
        checks[2].text.contains("as it was installed"),
        "{}",
        checks[2].text
    );
    assert!(!all_met(&checks));
}

#[test]
fn an_unknown_program_folder_is_one_unmet_item() {
    let checks = checks(
        &release(0, Some("ab")),
        Err(&io::Error::other("no executable")),
    );
    assert_eq!(checks.len(), 3);
    assert!(!checks[2].met);
    assert!(checks[2].text.contains("no executable"));
    assert_eq!(
        checks[0].text, "Package for this system: nova-commander-9.0.0-windows-x64.zip",
        "no size told when none is known"
    );
}

#[test]
fn too_little_space_is_told_with_both_sizes() {
    let temp = tempfile::tempdir().unwrap();
    let huge = release(u64::MAX / 8, Some("ab"));
    let space = space_check(temp.path(), huge.package.size);
    assert!(!space.met);
    assert!(
        space.text.contains("is needed: free some space"),
        "{}",
        space.text
    );
    let unknown = space_check(temp.path(), 0);
    assert!(
        unknown.text.contains("about 64.0 MB needed"),
        "{}",
        unknown.text
    );
}

#[test]
fn sizes_read_as_a_person_reads_them() {
    assert_eq!(size_text(0), "0 bytes");
    assert_eq!(size_text(1023), "1023 bytes");
    assert_eq!(size_text(1024), "1.0 KB");
    assert_eq!(size_text(15_960_994), "15.2 MB");
    assert_eq!(size_text(5 << 30), "5.0 GB");
    assert_eq!(size_text(u64::MAX), "1717986918.3 GB", "no overflow");
}
