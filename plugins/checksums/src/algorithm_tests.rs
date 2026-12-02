use super::*;

/// The standards' own vectors for "abc".
#[test]
fn each_sum_is_the_standards() {
    let expected = [
        (Algorithm::Crc32, "352441c2"),
        (Algorithm::Md5, "900150983cd24fb0d6963f7d28e17f72"),
        (Algorithm::Sha1, "a9993e364706816aba3e25717850c26c9cd0d89d"),
        (
            Algorithm::Sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            Algorithm::Sha512,
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
             2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
        ),
        (
            Algorithm::Sha3_512,
            "b751850b1a57168a5693cd924b6b096e08f621827444f70d884f5d0240d2712e\
             10e116e9192af3c91a7ec57647e3934057340b4cf408d5a56592f8274eec53f0",
        ),
    ];
    for (algorithm, sum) in expected {
        assert_eq!(sum_of(algorithm, b"abc"), sum, "{}", algorithm.name());
        assert_eq!(sum.len(), algorithm.hex_length());
    }
}

#[test]
fn a_file_is_summed_in_blocks_and_may_be_stopped() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("big.bin");
    let bytes: Vec<u8> = (0..BLOCK * 2 + 17).map(|at| (at % 251) as u8).collect();
    std::fs::write(&path, &bytes).unwrap();
    let mut told = Vec::new();
    let sum = file_sum(&path, Algorithm::Sha256, &mut |read| {
        told.push(read);
        true
    })
    .unwrap();
    assert_eq!(sum, sum_of(Algorithm::Sha256, &bytes));
    assert_eq!(told, [BLOCK as u64, BLOCK as u64, 17]);
    let mut blocks = 0;
    let stopped = file_sum(&path, Algorithm::Md5, &mut |_| {
        blocks += 1;
        false
    });
    assert!(matches!(stopped, Err(Failed::Stopped)));
    assert_eq!(blocks, 1, "stopped at the first block");
    assert!(matches!(
        file_sum(temp.path(), Algorithm::Md5, &mut |_| true),
        Err(Failed::Unread(_))
    ));
    assert!(matches!(
        file_sum(&temp.path().join("none"), Algorithm::Md5, &mut |_| true),
        Err(Failed::Unread(_))
    ));
    let empty = temp.path().join("empty");
    std::fs::write(&empty, b"").unwrap();
    let sum = file_sum(&empty, Algorithm::Crc32, &mut |_| true).unwrap();
    assert_eq!(sum, "00000000");
}

#[test]
fn names_extensions_and_lengths_are_integrity_checkers() {
    let names: Vec<&str> = ALL.iter().map(|one| one.name()).collect();
    assert_eq!(
        names,
        ["CRC32", "MD5", "SHA1", "SHA-256", "SHA-512", "SHA3-512"]
    );
    let extensions: Vec<&str> = ALL.iter().map(|one| one.extension()).collect();
    assert_eq!(
        extensions,
        [".sfv", ".md5", ".sha1", ".sha256", ".sha512", ".sha3"]
    );
    assert_eq!(Algorithm::Sha256.bsd_name(), "SHA256");
    assert_eq!(Algorithm::Sha512.bsd_name(), "SHA512");
    assert_eq!(Algorithm::Md5.bsd_name(), "MD5");
    assert_eq!(Algorithm::by_name(" sha-256 "), Some(Algorithm::Sha256));
    assert_eq!(Algorithm::by_name("Whirlpool"), None);
    for (at, one) in ALL.iter().enumerate() {
        assert_eq!(one.index(), at);
        assert_eq!(one.sfv(), *one == Algorithm::Crc32);
    }
}

#[test]
fn a_text_tells_which_sums_it_could_be() {
    assert_eq!(could_be("352441C2"), [Algorithm::Crc32]);
    assert_eq!(could_be(&"a".repeat(64)), [Algorithm::Sha256]);
    assert_eq!(
        could_be(&"0".repeat(128)),
        [Algorithm::Sha512, Algorithm::Sha3_512]
    );
    assert!(could_be("xyz").is_empty());
    assert!(could_be("").is_empty());
    assert!(could_be("1234567").is_empty());
    assert!(same_sum("ABCdef", " abcDEF "));
    assert!(!same_sum("abc", "abd"));
    assert_eq!(hex(&[0, 15, 255]), "000fff");
}
