use super::*;

const SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

#[test]
fn a_shell_computes_winscps_sums_by_their_programs() {
    let names: Vec<&str> = shell_sums().iter().map(|sum| sum.name).collect();
    assert_eq!(
        names,
        ["MD5", "SHA-1", "SHA-224", "SHA-256", "SHA-384", "SHA-512"]
    );
    assert_eq!(
        shell_line("sha256sum", "/home/u/my file"),
        "sha256sum \"/home/u/my file\""
    );
    assert_eq!(
        shell_sum(&format!("{SHA256}  /home/u/my file\n")).as_deref(),
        Some(SHA256)
    );
    assert_eq!(
        shell_sum(&format!("\\{SHA256}  /a\\\\b\n")).as_deref(),
        Some(SHA256),
        "GNU's mark of an escaped name"
    );
    assert_eq!(shell_sum("sha256sum: /x: No such file or directory"), None);
    assert_eq!(shell_sum(""), None);
}

#[test]
fn an_ftp_server_offers_what_its_feat_lists() {
    assert_eq!(
        hash_names("SHA-1;SHA-256*;MD5"),
        ["SHA-1", "SHA-256", "MD5"]
    );
    let hashes = hash_names("sha-256*;crc32");
    let names = |sums: Vec<Sum>| sums.iter().map(|sum| sum.name).collect::<Vec<_>>();
    assert_eq!(names(ftp_sums(&hashes, &[])), ["CRC32", "SHA-256"]);
    let commands = [
        "XMD5".to_string(),
        "xsha512".to_string(),
        "SIZE".to_string(),
    ];
    assert_eq!(names(ftp_sums(&[], &commands)), ["MD5", "SHA-512"]);
    assert!(ftp_sums(&[], &[]).is_empty());
}

#[test]
fn ftps_replies_give_their_sums() {
    // ProFTPD's (a range), FileZilla Server's (none), an earlier draft's.
    let proftpd = format!("213-Computing\r\n213 SHA-256 0-3 {SHA256} file\r\n");
    assert_eq!(hash_reply_sum(&proftpd).as_deref(), Some(SHA256));
    let filezilla = format!("213 SHA-256 {}", SHA256.to_ascii_uppercase());
    assert_eq!(hash_reply_sum(&filezilla).as_deref(), Some(SHA256));
    assert_eq!(hash_reply_sum("213 SHA-256 0-3 nothex file"), None);
    assert_eq!(
        x_reply_sum("250 900150983CD24FB0D6963F7D28E17F72").as_deref(),
        Some("900150983cd24fb0d6963f7d28e17f72")
    );
    assert_eq!(
        x_reply_sum("220 file.txt 352441c2").as_deref(),
        Some("352441c2")
    );
    assert_eq!(x_reply_sum("500 unknown command"), None);
    assert_eq!(ftp_name("/a b.txt"), "\"/a b.txt\"");
    assert_eq!(ftp_name("/ab.txt"), "/ab.txt");
}

#[test]
fn a_files_line_is_sha256sums_or_its_failure() {
    assert_eq!(result_line("a.txt", &Ok("abc".to_string())), "abc *a.txt");
    assert_eq!(
        result_line("a.txt", &Err("denied".to_string())),
        "a.txt: denied"
    );
}
