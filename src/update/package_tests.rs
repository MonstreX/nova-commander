use super::*;
use std::io::Write;

const TOP: &str = "nova-commander-9.0.0-windows-x64";

/// A zip at `path` with `entries`: a name ending with `/` a folder, else a file with its text.
pub fn zip_of(path: &Path, entries: &[(&str, &str)]) {
    let mut writer = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, text) in entries {
        match name.ends_with('/') {
            true => writer.add_directory(*name, options).unwrap(),
            false => {
                writer.start_file(*name, options).unwrap();
                writer.write_all(text.as_bytes()).unwrap();
            }
        }
    }
    writer.finish().unwrap();
}

/// A tar.gz at `path` with `files` (name, text, mode).
pub fn tar_gz_of(path: &Path, files: &[(&str, &str, u32)]) {
    let gz = flate2::write::GzEncoder::new(fs::File::create(path).unwrap(), Default::default());
    let mut builder = tar::Builder::new(gz);
    for (name, text, mode) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(text.len() as u64);
        header.set_mode(*mode);
        header.set_entry_type(tar::EntryType::Regular);
        builder
            .append_data(&mut header, name, text.as_bytes())
            .unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap();
}

fn read(root: &Path, inner: &str) -> String {
    fs::read_to_string(root.join(inner)).unwrap()
}

#[test]
fn a_zip_gives_its_files_below_the_packages_folder() {
    let temp = tempfile::tempdir().unwrap();
    let archive = temp.path().join("p.zip");
    zip_of(
        &archive,
        &[
            (&format!("{TOP}/"), ""),
            (&format!("{TOP}/nova-commander.exe"), "program"),
            (&format!("{TOP}/plugins/"), ""),
            (&format!("{TOP}/plugins/a/a.dll"), "plugin"),
        ],
    );
    let into = temp.path().join("out");
    let files = unpack(&archive, ZIP, &into).unwrap();
    let expected: Vec<PathBuf> = ["nova-commander.exe", "plugins/a/a.dll"]
        .iter()
        .map(|name| name.split('/').collect())
        .collect();
    assert_eq!(files, expected);
    assert_eq!(read(&into, "nova-commander.exe"), "program");
    assert_eq!(read(&into, "plugins/a/a.dll"), "plugin");
}

#[test]
fn a_tar_gz_gives_its_files_below_the_packages_folder() {
    let temp = tempfile::tempdir().unwrap();
    let archive = temp.path().join("p.tar.gz");
    let top = "nova-commander-9.0.0-linux-x86_64";
    tar_gz_of(
        &archive,
        &[
            (&format!("{top}/nova-commander"), "program", 0o755),
            (&format!("{top}/lang/NovaRus.lng"), "texts", 0o644),
        ],
    );
    let into = temp.path().join("out");
    let files = unpack(&archive, TAR_GZ, &into).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(read(&into, "nova-commander"), "program");
    assert_eq!(read(&into, "lang/NovaRus.lng"), "texts");
}

#[test]
fn a_name_leaving_the_packages_folder_refuses_the_whole_package() {
    let temp = tempfile::tempdir().unwrap();
    for evil in [
        format!("{TOP}/../evil.txt"),
        "/evil.txt".to_string(),
        format!("{TOP}/a\\..\\..\\evil.txt"),
        "C:/evil.txt".to_string(),
    ] {
        let mut top = None;
        assert!(inner_path(&evil, &mut top).is_err(), "{evil}");
    }
    let mut top = None;
    inner_path(&format!("{TOP}/a.txt"), &mut top).unwrap();
    assert!(
        inner_path("other-folder/b.txt", &mut top).is_err(),
        "one folder only"
    );
    assert_eq!(inner_path(&format!("{TOP}/"), &mut top).unwrap(), None);

    let archive = temp.path().join("evil.zip");
    zip_of(
        &archive,
        &[(&format!("{TOP}/good.txt"), "x"), ("../evil.txt", "x")],
    );
    let error = unpack(&archive, ZIP, &temp.path().join("out")).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(!temp.path().join("evil.txt").exists());
}

#[test]
fn links_in_a_zip_are_passed_over() {
    let temp = tempfile::tempdir().unwrap();
    let archive = temp.path().join("links.zip");
    let mut writer = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    // A link first: it does not name the package's folder.
    writer
        .add_symlink("elsewhere/link", "/etc/passwd", options)
        .unwrap();
    writer.start_file(format!("{TOP}/a.txt"), options).unwrap();
    writer.write_all(b"a").unwrap();
    writer
        .add_symlink(format!("{TOP}/link"), "../../outside", options)
        .unwrap();
    writer.finish().unwrap();
    let into = temp.path().join("out");
    let files = unpack(&archive, ZIP, &into).unwrap();
    assert_eq!(files, [PathBuf::from("a.txt")]);
    assert!(fs::symlink_metadata(into.join("link")).is_err());
}

/// A tar.gz with a pax global header first, a symbolic link and a hard link, then one file.
fn tar_with_links(path: &Path, top: &str) {
    let gz = flate2::write::GzEncoder::new(fs::File::create(path).unwrap(), Default::default());
    let mut builder = tar::Builder::new(gz);
    let mut pax = tar::Header::new_ustar();
    let record = b"18 comment=nothing\n";
    pax.set_size(record.len() as u64);
    pax.set_entry_type(tar::EntryType::XGlobalHeader);
    builder
        .append_data(&mut pax, "pax_global_header", &record[..])
        .unwrap();
    for (kind, name) in [
        (tar::EntryType::Symlink, "symlink"),
        (tar::EntryType::Link, "hardlink"),
    ] {
        let mut link = tar::Header::new_gnu();
        link.set_size(0);
        link.set_entry_type(kind);
        builder
            .append_link(&mut link, format!("{top}/{name}"), "/etc/passwd")
            .unwrap();
    }
    let mut file = tar::Header::new_gnu();
    file.set_size(1);
    file.set_mode(0o755);
    file.set_entry_type(tar::EntryType::Regular);
    builder
        .append_data(&mut file, format!("{top}/nova-commander"), &b"p"[..])
        .unwrap();
    builder.into_inner().unwrap().finish().unwrap();
}

#[test]
fn a_tar_s_headers_and_links_are_passed_over() {
    let temp = tempfile::tempdir().unwrap();
    let archive = temp.path().join("links.tar.gz");
    tar_with_links(&archive, "nova-commander-9.0.0-linux-x86_64");
    let into = temp.path().join("out");
    let files = unpack(&archive, TAR_GZ, &into).unwrap();
    assert_eq!(files, [PathBuf::from("nova-commander")]);
    assert!(fs::symlink_metadata(into.join("symlink")).is_err());
    assert!(fs::symlink_metadata(into.join("hardlink")).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(into.join("nova-commander"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111, "the program stays runnable");
    }
}

#[test]
fn the_updaters_own_folder_is_never_in_a_package() {
    let mut top = None;
    assert!(inner_path(&format!("{TOP}/.nc-update/old.txt"), &mut top).is_err());
    assert!(inner_path(&format!("{TOP}/plugins/.nc-update"), &mut top).is_ok());
}

#[test]
fn odd_names_are_refused_and_a_leading_dot_is_passed_over() {
    for odd in [
        format!("{TOP}\\a.txt"),
        format!("{TOP}/a.txt:stream"),
        "./".to_string(),
        String::new(),
    ] {
        let mut top = None;
        assert!(inner_path(&odd, &mut top).is_err(), "{odd:?}");
    }
    let mut top = None;
    let inner = inner_path(&format!("./{TOP}/lang/NovaRus.lng"), &mut top).unwrap();
    assert_eq!(inner, Some(["lang", "NovaRus.lng"].iter().collect()));
    assert_eq!(top.as_deref(), Some(TOP));
}

/// A tar.gz at `path` with `entries`: a name ending with `/` a folder, else a file with its text.
fn tar_gz_with_folders(path: &Path, entries: &[(&str, &str)]) {
    let gz = flate2::write::GzEncoder::new(fs::File::create(path).unwrap(), Default::default());
    let mut builder = tar::Builder::new(gz);
    for (name, text) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(text.len() as u64);
        let (kind, mode) = match name.ends_with('/') {
            true => (tar::EntryType::Directory, 0o755),
            false => (tar::EntryType::Regular, 0o644),
        };
        header.set_entry_type(kind);
        header.set_mode(mode);
        builder
            .append_data(&mut header, name, text.as_bytes())
            .unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap();
}

#[test]
fn a_tar_s_folders_are_made_but_not_listed() {
    let temp = tempfile::tempdir().unwrap();
    let archive = temp.path().join("p.tar.gz");
    tar_gz_with_folders(
        &archive,
        &[
            (&format!("{TOP}/"), ""),
            (&format!("{TOP}/lang/"), ""),
            (&format!("{TOP}/lang/NovaRus.lng"), "texts"),
        ],
    );
    let into = temp.path().join("out");
    let files = unpack(&archive, TAR_GZ, &into).unwrap();
    assert_eq!(files, [["lang", "NovaRus.lng"].iter().collect::<PathBuf>()]);
    assert_eq!(read(&into, "lang/NovaRus.lng"), "texts");
}

#[test]
fn a_tar_with_a_second_folder_or_the_updaters_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    for (index, bad) in [
        "other/b.txt".to_string(),
        format!("{TOP}/.nc-update/old.txt"),
    ]
    .iter()
    .enumerate()
    {
        let archive = temp.path().join(format!("bad{index}.tar.gz"));
        tar_gz_with_folders(&archive, &[(&format!("{TOP}/a.txt"), "a"), (bad, "x")]);
        let into = temp.path().join(format!("out{index}"));
        let error = unpack(&archive, TAR_GZ, &into).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{bad}");
        assert!(!into.join(".nc-update").exists(), "{bad}");
    }
}

#[test]
fn a_file_that_is_no_package_is_an_error() {
    let temp = tempfile::tempdir().unwrap();
    let archive = temp.path().join("p.zip");
    fs::write(&archive, b"not a zip").unwrap();
    assert!(unpack(&archive, ZIP, &temp.path().join("out")).is_err());
    assert!(unpack(&archive, TAR_GZ, &temp.path().join("out")).is_err());
    assert!(unpack(&archive, ".rar", &temp.path().join("out")).is_err());
}
