use super::*;

/// WinSCP's `EncryptPassword` as its format is described (`SimpleEncryptChar`: `!byte ^ 0xA3` as two hex
/// digits): the flag, the version and the length, `filler` bytes, the key and the password.
fn obfuscated(password: &str, key: &str, filler: u8) -> String {
    let char_of = |byte: u8| format!("{:02X}", !byte ^ MAGIC);
    let whole = format!("{key}{password}");
    let mut text =
        char_of(FLAG) + &char_of(INTERNAL) + &char_of(u8::try_from(whole.len()).unwrap());
    text += &char_of(filler);
    for at in 0..filler {
        text += &char_of(at.wrapping_mul(37));
    }
    for byte in whole.bytes() {
        text += &char_of(byte);
    }
    text
}

fn netbox_file(password: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<NetBox version="2.1">
  <Sessions>
    <Session name="Work/db%20one">
      <Version>2.4.3.0</Version>
      <HostName>db.example.com</HostName>
      <PortNumber>2222</PortNumber>
      <UserName>admin</UserName>
      <Password>{password}</Password>
      <FSProtocol>SFTP (SCP)</FSProtocol>
      <PublicKeyFile>C:\keys\db.ppk</PublicKeyFile>
      <RemoteDirectory>/srv/www</RemoteDirectory>
      <Compression>true</Compression>
      <TryAgent>false</TryAgent>
      <PostLoginCommands>one&#10;two</PostLoginCommands>
    </Session>
  </Sessions>
</NetBox>
"#
    )
}

/// A tester's request (2026-12-02): FAR's NetBox sessions come over by its "Export" files - the name with
/// its folders, the protocol, the address, the login, the key, the password read back, the other settings
/// under their WinSCP names with flags as `1` / `0`, a multi-line one left out.
#[test]
fn a_netbox_export_becomes_a_session() {
    let text = netbox_file(&obfuscated("s3cret word", "admindb.example.com", 7));
    assert!(is_netbox_text(&text));
    let sessions = read(&text);
    assert_eq!(sessions.len(), 1);
    let Imported { name, session } = &sessions[0];
    assert_eq!(name, "Work/db one");
    assert_eq!(
        (session.protocol, session.scp_fallback),
        (Protocol::Sftp, true)
    );
    assert_eq!(
        (session.host.as_str(), session.port),
        ("db.example.com", 2222)
    );
    assert_eq!(session.user, "admin");
    assert_eq!(session.password, "s3cret word");
    assert_eq!(session.private_key, r"C:\keys\db.ppk");
    let other = |key: &str| {
        (session.other.iter())
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(other("RemoteDirectory"), Some("/srv/www"));
    assert_eq!(other("Compression"), Some("1"));
    assert_eq!(other("TryAgent"), Some("0"));
    assert_eq!(other("PostLoginCommands"), None, "a line of its own each");
    assert_eq!(other("Version"), None);
    assert_eq!(other("Password"), None, "the password is the session's own");
}

#[test]
fn the_obfuscation_reads_back_only_with_its_key() {
    let text = obfuscated("pass", "userhost", 0);
    assert_eq!(deobfuscated(&text, "userhost").as_deref(), Some("pass"));
    assert_eq!(deobfuscated(&text, "otherhost"), None, "another key");
    assert_eq!(deobfuscated("zz", "userhost"), None, "not hex");
    assert_eq!(deobfuscated("", "userhost"), None);
    assert_eq!(password(Some("plain"), Some(&text), "x"), "plain");
    assert_eq!(password(None, None, "x"), "");
}

#[test]
fn the_protocols_and_encryptions_are_winscps() {
    assert_eq!(protocol_of("SCP"), (Protocol::Scp, false));
    assert_eq!(protocol_of("SFTP"), (Protocol::Sftp, false));
    assert_eq!(protocol_of("FTP"), (Protocol::Ftp, false));
    assert_eq!(protocol_of("WebDAV"), (Protocol::WebDav, false));
    assert_eq!(protocol_of("S3"), (Protocol::S3, false));
    assert_eq!(encryption_of("1"), Encryption::Implicit);
    assert_eq!(encryption_of("3"), Encryption::Explicit);
    assert_eq!(encryption_of("0"), Encryption::None);
    assert!(!is_netbox_text("Protocol=sftp\nHost=a\n"));
    assert!(read("<?xml version=\"1.0\"?><NetBox version=\"2.1\"/>").is_empty());
}
