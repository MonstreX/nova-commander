use super::*;

#[test]
fn windows_codes_are_told_as_integrity_checker_tells_them() {
    assert_eq!(status_text(0), "File signature is valid");
    let code = |value: u32| value.cast_signed();
    assert_eq!(
        status_text(code(0x800B_0100)),
        "File is not signed or signature is not recognized"
    );
    assert_eq!(
        status_text(code(0x800B_010A)),
        "A certificate chain could not be built to a trusted root authority."
    );
    assert_eq!(
        status_text(code(0x8009_6010)),
        "The digital signature of the object did not verify."
    );
    assert_eq!(
        status_text(-1),
        "Something went wrong. Unrecognized response."
    );
}
