use super::*;

/// `TRUST_E_NOSIGNATURE` and `TRUST_E_SUBJECT_FORM_UNKNOWN`: what an unsigned file of no signed kind gets.
const NO_SIGNATURE: [u32; 2] = [0x800B_0100, 0x800B_0003];

#[test]
fn an_unsigned_file_is_not_valid() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("plain.txt");
    std::fs::write(&file, b"no signature here").unwrap();
    let status = verify_signature(&file);
    assert!(
        NO_SIGNATURE.contains(&status.cast_unsigned()),
        "{status:#x}"
    );
    assert_ne!(
        verify_signature(&temp.path().join("none.exe")),
        0,
        "not there"
    );
}
