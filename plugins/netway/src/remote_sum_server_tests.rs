//! A file's checksum computed on the tests' server by its shell (U3e): the command's quoting, the
//! output's parsing, a file that is not there told.

use super::*;
use crate::remote_sum::{SUMS, Sum, shell_sums};

fn sum(name: &str) -> Sum {
    SUMS.into_iter().find(|sum| sum.name == name).unwrap()
}

#[test]
fn the_servers_shell_computes_the_sums() {
    let folders = Folders::new();
    let srv = folders.root().join("srv");
    fs::write(srv.join("my file.txt"), "abc").unwrap();
    let session = folders.session();
    assert_eq!(session.sftp.sums(), shell_sums(), "a session with a shell");
    let of = |name: &str, path: &str| {
        (session.runtime)
            .wait(session.sftp.checksum(path, sum(name)), &|| false)
            .unwrap()
    };
    assert_eq!(
        of("SHA-256", "/srv/my file.txt").as_deref(),
        Ok("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    );
    assert_eq!(
        of("MD5", "/srv/my file.txt").as_deref(),
        Ok("900150983cd24fb0d6963f7d28e17f72")
    );
    assert_eq!(
        of("SHA-1", "/srv/my file.txt").as_deref(),
        Ok("a9993e364706816aba3e25717850c26c9cd0d89d")
    );
    let missing = of("SHA-256", "/srv/none.txt");
    assert!(
        missing
            .as_ref()
            .is_err_and(|failure| failure.contains("No such file")),
        "{missing:?}"
    );
    // A program the server has not: its "not found".
    let absent = of("SHA-384", "/srv/my file.txt");
    assert!(
        absent
            .as_ref()
            .is_err_and(|failure| failure.contains("not found")),
        "{absent:?}"
    );
}
