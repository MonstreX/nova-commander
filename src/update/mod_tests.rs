use super::*;
use crate::update::package::tests::zip_of;
use crate::update::release::Asset;
use crate::update::test_server::serve;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

const TOP: &str = "nova-commander-9.0.0-windows-x64";

fn sha256_hex(bytes: &[u8]) -> String {
    (Sha256::digest(bytes).iter())
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A program's folder, a release whose zip the local server gives, and the zip's bytes.
fn program_and_release(sum: Option<&str>) -> (tempfile::TempDir, PathBuf, Release) {
    let temp = tempfile::tempdir().unwrap();
    let zip = temp.path().join("made.zip");
    zip_of(
        &zip,
        &[
            (&format!("{TOP}/nova-commander.exe"), "new program"),
            (&format!("{TOP}/lang/NovaRus.lng"), "new texts"),
        ],
    );
    let bytes = fs::read(&zip).unwrap();
    let sum = sum.map_or_else(|| sha256_hex(&bytes), str::to_string);
    let address = serve(vec![("/pkg".to_string(), bytes.clone())]);
    let program = temp.path().join("program");
    fs::create_dir_all(program.join("settings")).unwrap();
    fs::write(program.join("nova-commander.exe"), "old program").unwrap();
    fs::write(program.join("settings").join("settings.json"), "the user's").unwrap();
    let release = Release {
        version: semver::Version::new(9, 0, 0),
        notes: String::new(),
        published: None,
        package: Asset {
            name: format!("{TOP}.zip"),
            size: bytes.len() as u64,
            url: format!("{address}/pkg"),
            sha256: Some(sum),
        },
    };
    (temp, program, release)
}

fn text(program: &Path, inner: &str) -> String {
    fs::read_to_string(program.join(inner)).unwrap()
}

#[test]
fn a_release_is_downloaded_checked_unpacked_and_put_in_place() {
    let (_temp, program, release) = program_and_release(None);
    let done = AtomicU64::new(0);
    update_to(&release, &program, &done, &|| false).unwrap();
    assert_eq!(
        done.load(Ordering::Relaxed),
        release.package.size,
        "counted"
    );
    assert_eq!(text(&program, "nova-commander.exe"), "new program");
    assert_eq!(text(&program, "lang/NovaRus.lng"), "new texts");
    assert_eq!(text(&program, "settings/settings.json"), "the user's");
    assert_eq!(text(&program, "nova-commander.exe.nc-old"), "old program");
    let left: Vec<String> = fs::read_dir(program.join(install::FOLDER))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        left,
        ["old.txt"],
        "the work folder gone, the old files' list kept"
    );
}

#[test]
fn a_package_whose_sum_differs_is_not_installed() {
    let wrong = "0".repeat(64);
    let (_temp, program, release) = program_and_release(Some(&wrong));
    let error = update_to(&release, &program, &AtomicU64::new(0), &|| false).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(error.to_string().contains("checksum"), "{error}");
    assert_eq!(text(&program, "nova-commander.exe"), "old program");
    assert!(
        !program.join(install::FOLDER).exists(),
        "nothing left behind"
    );
}

#[test]
fn a_release_without_a_sum_is_not_downloaded() {
    let (_temp, program, mut release) = program_and_release(None);
    release.package.sha256 = None;
    let done = AtomicU64::new(0);
    assert!(update_to(&release, &program, &done, &|| false).is_err());
    assert_eq!(done.load(Ordering::Relaxed), 0);
    assert!(!program.join(install::FOLDER).exists());
}

#[test]
fn a_stopped_download_changes_nothing() {
    let (_temp, program, release) = program_and_release(None);
    let error = update_to(&release, &program, &AtomicU64::new(0), &|| true).unwrap_err();
    assert!(net::is_stopped(&error));
    assert_eq!(text(&program, "nova-commander.exe"), "old program");
    assert!(!program.join(install::FOLDER).exists());
}

#[test]
fn esc_after_the_download_installs_nothing() {
    let (_temp, program, release) = program_and_release(None);
    let done = AtomicU64::new(0);
    let size = release.package.size;
    // Esc pressed as the last block came: the check and the unpacking stop before any file moves.
    let stop = || done.load(Ordering::Relaxed) >= size;
    let error = update_to(&release, &program, &done, &stop).unwrap_err();
    assert!(net::is_stopped(&error), "{error}");
    assert_eq!(text(&program, "nova-commander.exe"), "old program");
    assert!(!program.join(install::FOLDER).exists());
}

#[test]
fn a_package_longer_than_the_release_says_is_not_installed() {
    let (_temp, program, mut release) = program_and_release(None);
    release.package.size -= 1;
    let error = update_to(&release, &program, &AtomicU64::new(0), &|| false).unwrap_err();
    assert!(error.to_string().contains("longer"), "{error}");
    assert_eq!(text(&program, "nova-commander.exe"), "old program");
    assert!(!program.join(install::FOLDER).exists());
}

#[test]
fn esc_while_unpacking_moves_no_file() {
    let (_temp, program, release) = program_and_release(None);
    let folder = program.join(install::FOLDER);
    // Esc pressed as the package's files came out: none of them is put in place.
    let stop = || {
        (fs::read_dir(&folder).into_iter().flatten().flatten()).any(|stage| {
            stage
                .path()
                .join("package")
                .join("nova-commander.exe")
                .exists()
        })
    };
    let error = update_to(&release, &program, &AtomicU64::new(0), &stop).unwrap_err();
    assert!(net::is_stopped(&error), "{error}");
    assert_eq!(text(&program, "nova-commander.exe"), "old program");
    assert!(!program.join("lang").exists());
    assert!(!folder.exists());
}

#[test]
fn a_release_that_gives_no_size_is_not_bounded() {
    let (_temp, program, mut release) = program_and_release(None);
    release.package.size = 0;
    update_to(&release, &program, &AtomicU64::new(0), &|| false).unwrap();
    assert_eq!(text(&program, "nova-commander.exe"), "new program");
}

#[test]
fn a_package_of_another_kind_is_not_downloaded() {
    let (_temp, program, mut release) = program_and_release(None);
    release.package.name = format!("{TOP}.rar");
    let done = AtomicU64::new(0);
    let error = update_to(&release, &program, &done, &|| false).unwrap_err();
    assert!(error.to_string().contains(".rar"), "{error}");
    assert_eq!(done.load(Ordering::Relaxed), 0);
    assert_eq!(text(&program, "nova-commander.exe"), "old program");
    assert!(!program.join(install::FOLDER).exists());
}

#[test]
fn a_failed_update_keeps_an_earlier_updates_list() {
    let wrong = "0".repeat(64);
    let (_temp, program, release) = program_and_release(Some(&wrong));
    let folder = program.join(install::FOLDER);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("old.txt"), "a.dll.nc-old\n").unwrap();
    assert!(update_to(&release, &program, &AtomicU64::new(0), &|| false).is_err());
    let left: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["old.txt"], "the work folder gone, the list kept");
    assert_eq!(text(&folder, "old.txt"), "a.dll.nc-old\n");
}

#[test]
fn a_releases_list_is_kept_up_to_its_most() {
    use std::io::Write;
    let mut list = Limited(Vec::new());
    list.write_all(&vec![b' '; MOST_LIST - 1]).unwrap();
    list.write_all(b" ").unwrap();
    assert_eq!(list.0.len(), MOST_LIST);
    assert!(list.write_all(b" ").is_err(), "one byte more");
}

#[test]
fn a_program_folder_that_cannot_be_written_is_told_with_its_path() {
    let (temp, _program, release) = program_and_release(None);
    let file = temp.path().join("a file");
    fs::write(&file, "not a folder").unwrap();
    let error = update_to(&release, &file, &AtomicU64::new(0), &|| false).unwrap_err();
    assert!(error.to_string().contains("a file"), "{error}");
    assert!(error.to_string().contains("cannot be written"), "{error}");
}
