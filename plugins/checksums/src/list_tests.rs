use super::*;

const MD5: &str = "900150983cd24fb0d6963f7d28e17f72";
const SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn entry(name: &str, sum: &str, algorithm: Algorithm) -> Entry {
    Entry {
        name: name.to_string(),
        sum: sum.to_string(),
        algorithm,
    }
}

#[test]
fn a_list_is_written_as_integrity_checker_writes_it() {
    let entries = [
        entry(r"sub\a.txt", MD5, Algorithm::Md5),
        entry("b c.txt", MD5, Algorithm::Md5),
    ];
    assert_eq!(
        text_of(&entries, false),
        format!("{HEADER}\n\n{MD5} *sub\\a.txt\n{MD5} *b c.txt\n")
    );
    assert_eq!(
        entries[0].line(true),
        format!("{MD5} *a.txt"),
        "beside its file"
    );
    let crc = entry("sub/a.txt", "352441c2", Algorithm::Crc32);
    assert_eq!(crc.line(false), "sub/a.txt 352441c2");
    assert_eq!(crc.line(true), "a.txt 352441c2");
    assert_eq!(last_part("plain"), "plain");
}

#[test]
fn what_is_written_is_read_back() {
    let entries = vec![
        entry(r"sub\a.txt", SHA256, Algorithm::Sha256),
        entry("b c.txt", SHA256, Algorithm::Sha256),
    ];
    assert_eq!(read(&text_of(&entries, false), ".sha256"), Some(entries));
    let crc = vec![entry("x y.bin", "352441C2", Algorithm::Crc32)];
    assert_eq!(read(&text_of(&crc, false), ".sfv"), Some(crc));
}

#[test]
fn sha256sums_own_forms_are_read() {
    // The text form (two blanks), a byte order mark, CRLF lines, comments.
    let text = format!("\u{feff}# made\r\n{SHA256}  a.txt\r\n  ; note\r\n\r\n{SHA256} *b.txt\r\n");
    assert_eq!(
        read(&text, ".txt"),
        Some(vec![
            entry("a.txt", SHA256, Algorithm::Sha256),
            entry("b.txt", SHA256, Algorithm::Sha256),
        ])
    );
}

#[test]
fn bsd_lines_name_their_sums() {
    let text = format!("SHA256 (a (1).txt) = {SHA256}\nMD5 (b.txt) = {MD5}\nnot a line\n");
    assert_eq!(
        read(&text, ".lst"),
        Some(vec![
            entry("a (1).txt", SHA256, Algorithm::Sha256),
            entry("b.txt", MD5, Algorithm::Md5),
        ])
    );
    assert_eq!(read("WHIRL (a) = 00ff\n", ".lst"), None, "no such sum");
    assert_eq!(read("SHA256 (a) =00ff\n", ".lst"), None, "its blanks");
}

#[test]
fn equal_lengths_are_told_by_the_extension() {
    let long = "0".repeat(128);
    let line = format!("{long} *a\n");
    let read_as = |extension| read(&line, extension).unwrap()[0].algorithm;
    assert_eq!(read_as(".sha3"), Algorithm::Sha3_512);
    assert_eq!(read_as(".SHA512"), Algorithm::Sha512);
    assert_eq!(read_as(".txt"), Algorithm::Sha512, "the first that fits");
}

#[test]
fn a_text_that_is_no_list_is_none_and_odd_lines_are_passed_over() {
    assert_eq!(read("hello world\n", ".md5"), None);
    assert_eq!(read("", ".md5"), Some(Vec::new()), "nothing to check");
    assert_eq!(read(&format!("{MD5} *a?b\n"), ".md5"), None, "no such name");
    let text = format!("{MD5} *a\n{SHA256} *b\nbroken\n{MD5} *c\n");
    let names: Vec<String> = read(&text, ".md5")
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, ["a", "c"]);
    let long = format!(r"{MD5} *\\?\C:\a.txt");
    assert_eq!(read(&long, ".md5").unwrap()[0].name, r"\\?\C:\a.txt");
}
