use super::*;

#[test]
fn an_exported_file_is_named_by_the_whole_name() {
    assert_eq!(export_file_name("Work/Prod/db"), "Work-Prod-db.netway");
    assert_eq!(
        export_file_name("root@example.com"),
        "root@example.com.netway"
    );
}

#[test]
fn a_file_comes_in_named_without_its_extension() {
    assert_eq!(
        import_name(&Path::new("x").join("Work-Prod-db.netway")).as_deref(),
        Some("Work-Prod-db")
    );
    assert_eq!(import_name(Path::new("db")).as_deref(), Some("db"));
    // One that cannot be a session's name stays out.
    assert_eq!(import_name(Path::new("db .netway")), None);
}

/// A tester's request (2026-12-02): FAR's NetBox "Export" files copied onto the sessions panel come in as
/// sessions under their names with their folders (the file's name for one the plugin cannot take); the
/// plugin's own files as they are; Enter's reading of a `.netbox` file gives its session.
#[test]
fn netbox_files_come_in_with_their_sessions_names() {
    let temp = tempfile::tempdir().unwrap();
    let netbox = |name: &str| {
        format!(
            "<?xml version=\"1.0\"?>\n<NetBox version=\"2.1\"><Sessions><Session name=\"{name}\">\
             <HostName>db.example.com</HostName><UserName>admin</UserName>\
             <PasswordPlain>pw</PasswordPlain><FSProtocol>FTP</FSProtocol><Ftps>1</Ftps>\
             </Session></Sessions></NetBox>\n"
        )
    };
    let exported = temp.path().join("Work-db.netbox");
    fs::write(&exported, netbox("Work/db")).unwrap();
    let came = incoming(&exported);
    assert_eq!(came.len(), 1);
    assert_eq!(came[0].0, "Work/db");
    let Incoming::NetBox(session) = &came[0].1 else {
        panic!("NetBox's session");
    };
    assert_eq!(
        (session.protocol, session.encryption),
        (
            crate::session::Protocol::Ftp,
            crate::session::Encryption::Implicit
        )
    );
    assert_eq!(session.password, "pw");
    let odd = temp.path().join("odd.netbox");
    fs::write(&odd, netbox("bad*name")).unwrap();
    assert_eq!(incoming(&odd)[0].0, "odd", "the file's name instead");
    let own = temp.path().join("mine.netway");
    fs::write(&own, "Protocol=sftp\nHost=h\n").unwrap();
    assert!(matches!(incoming(&own).as_slice(), [(name, Incoming::Text(_))] if name == "mine"));
    let other = temp.path().join("notes.txt");
    fs::write(&other, "nothing").unwrap();
    assert!(incoming(&other).is_empty());
    let loaded = crate::store::load_file(&exported).unwrap();
    assert_eq!(loaded.session.host, "db.example.com");
    assert!(!loaded.password_lost);
}

#[test]
fn the_export_asks_with_the_name_or_how_many() {
    assert_eq!(export_prompt(&["db"]), "Export session \"db\" to:");
    assert_eq!(export_prompt(&["db", "Work"]), "Export 2 session(s) to:");
}

#[test]
fn a_relative_folder_is_the_programs() {
    let base = std::env::temp_dir();
    assert_eq!(typed_folder("out", Some(&base)), base.join("out"));
    assert_eq!(typed_folder(" \"out\" ", None), PathBuf::from("out"));
    let absolute = base.join("abs");
    let typed = absolute.to_string_lossy();
    assert_eq!(typed_folder(&typed, Some(Path::new("elsewhere"))), absolute);
}
