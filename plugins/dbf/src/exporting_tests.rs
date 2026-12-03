//! Review C2: an export never writes over the open table, and writes its file whole or not at all.

use super::*;

#[test]
fn the_table_is_the_same_file_under_any_of_its_names() {
    let dir = tempfile::tempdir().unwrap();
    let table = dir.path().join("t.dbf");
    std::fs::write(&table, b"table").unwrap();
    let dotted = dir.path().join(".").join("t.dbf");
    let upper = dir.path().join("T.DBF");
    assert!(same_file(&dotted, &table));
    assert!(same_file(&upper, &table));
    assert!(!same_file(&dir.path().join("u.dbf"), &table));
    assert!(!same_file(
        &dir.path().join("none.dbf"),
        &dir.path().join("gone.dbf")
    ));
}

#[test]
fn a_file_is_put_in_place_only_when_written_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.txt");
    std::fs::write(&path, b"old").unwrap();
    let failed = write_whole(&path, |part| {
        std::fs::write(part, b"half")?;
        Err::<(), _>(std::io::Error::other("broken"))
    });
    assert!(failed.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"old");
    assert!(
        !dir.path().join("out.txt.part").exists(),
        "the part removed"
    );
    let done = write_whole(&path, |part| std::fs::write(part, b"new").map(|()| 7));
    assert_eq!(done.unwrap(), 7);
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    assert!(!dir.path().join("out.txt.part").exists());
}

/// Two files that both exist are the same only when they are one file; names differing only in case
/// are the same though neither exists yet.
#[test]
fn two_files_are_told_apart_and_a_name_matches_whatever_its_case() {
    let dir = tempfile::tempdir().unwrap();
    let table = dir.path().join("t.dbf");
    let other = dir.path().join("u.dbf");
    std::fs::write(&table, b"table").unwrap();
    std::fs::write(&other, b"other").unwrap();
    assert!(!same_file(&other, &table), "both exist: two files");
    assert!(!same_file(&table, &other));
    assert!(same_file(&table, &table));
    assert!(
        same_file(&dir.path().join("NEW.DBF"), &dir.path().join("new.dbf")),
        "the same name in another case, neither written yet"
    );
    assert!(
        !same_file(&dir.path().join("new.dbf"), &table),
        "only one of them exists"
    );
    assert!(!same_file(&table, &dir.path().join("new.dbf")));
}

/// The writer is given `<path>.part`, never the file itself, and the file is untouched until it ends.
#[test]
fn the_writer_writes_beside_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.txt");
    std::fs::write(&path, b"old").unwrap();
    let done = write_whole(&path, |part| {
        assert_eq!(part, dir.path().join("out.txt.part"));
        assert_eq!(std::fs::read(&path).unwrap(), b"old", "untouched meanwhile");
        std::fs::write(part, b"new")
    });
    assert!(done.is_ok());
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
}

/// A whole file that cannot take the name (a folder is there) is removed, the error told.
#[test]
fn a_part_that_cannot_take_the_name_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.txt");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("inside.txt"), b"kept").unwrap();
    let failed = write_whole(&path, |part| std::fs::write(part, b"whole"));
    assert!(failed.is_err(), "a folder is no file to replace");
    assert!(
        !dir.path().join("out.txt.part").exists(),
        "the part removed"
    );
    assert_eq!(std::fs::read(path.join("inside.txt")).unwrap(), b"kept");
}

/// A writer's error is the one told, the part it never made no harm.
#[test]
fn the_writers_own_error_is_told() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.txt");
    let failed = write_whole(&path, |_| {
        Err::<(), _>(std::io::Error::new(
            std::io::ErrorKind::Interrupted,
            "cancelled",
        ))
    });
    let error = failed.unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Interrupted);
    assert_eq!(error.to_string(), "cancelled");
    assert!(!path.exists(), "nothing written in its place");
}
