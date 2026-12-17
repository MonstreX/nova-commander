use super::*;
use crate::torrent::tests::full;

fn opened(data: &[u8]) -> Result<Opened, Error> {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("some.torrent");
    std::fs::write(&path, data).unwrap();
    Opened::read(&path)
}

#[test]
fn a_torrent_opened() {
    let opened = opened(&full()).unwrap();
    assert_eq!(opened.title, "some.torrent");
    let info = opened.find("/Torrent info.txt").unwrap();
    assert_eq!(info.kind, Kind::Info);
    assert_eq!(usize::try_from(info.size).unwrap(), opened.text.len());
    let dated = opened.dated(info.listed(), info.kind);
    let created = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    assert_eq!(dated.modified, Some(created));
    let file = opened.find("/Some name/a.txt").unwrap();
    assert_eq!(opened.dated(file.listed(), file.kind).modified, None);
    let missing = opened.find("/none").unwrap_err();
    assert_eq!(missing.kind, ErrorKind::NotFound);
}

#[test]
fn only_the_info_file_has_data() {
    let opened = opened(&full()).unwrap();
    let names = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    let info = names(&["Torrent info.txt"]);
    assert_eq!(dataless(&opened, "/", &info), None);
    let both = names(&["Torrent info.txt", "Some name"]);
    assert_eq!(dataless(&opened, "/", &both), Some(&both[1]));
    let file = names(&["a.txt"]);
    assert_eq!(dataless(&opened, "/Some name", &file), Some(&file[0]));
    assert_eq!(dataless(&opened, "/", &[]), None);
}

#[test]
fn what_is_no_torrent_is_told_by_its_name() {
    for data in [&b"text"[..], b"d1:ai1ee", b""] {
        let error = opened(data).err().unwrap();
        assert!(error.message.contains("some.torrent"), "{}", error.message);
    }
    let missing = bytes_of(Path::new("no-such-folder/x.torrent")).unwrap_err();
    assert!(missing.message.contains("x.torrent"));
}

#[test]
fn a_command_names_a_file() {
    let folder = Path::new("folder");
    let some = Some(folder.join("a b.torrent"));
    assert_eq!(named(" \"a b.torrent\" ", Some(folder)), some);
    assert_eq!(named("a", None), Some(PathBuf::from("a")));
    assert_eq!(named(" \"\" ", Some(folder)), None);
}
