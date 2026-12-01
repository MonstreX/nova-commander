use super::*;

#[test]
fn a_key_is_named_as_the_program_names_it() {
    assert_eq!(key_name("F1"), "F1");
    assert_eq!(key_name(" f1 "), "F1");
    assert_eq!(key_name(""), "F1", "FAR's default");
    assert_eq!(key_name("shift+ctrl+f12"), "Ctrl+Shift+F12");
    assert_eq!(
        key_name("ALT+ctrl+h"),
        "Ctrl+Alt+H",
        "a letter with Ctrl or Alt in capitals"
    );
    assert_eq!(key_name("Shift+Enter"), "Shift+Enter");
    assert_eq!(key_name("Ctrl+"), "Ctrl+", "a plus alone is the key");
    assert_eq!(
        key_name("Ctrl+F"),
        "Ctrl+F",
        "a letter F, not a function key"
    );
    assert_eq!(key_name("ctrl+pgdn"), "Ctrl+PgDn", "a key named by a word");
    // Review R1v D10: a name no key has is FAR's F1 (`FarNameToInputRecord` failing), not a key that
    // never comes.
    assert_eq!(key_name("Ctrl+Bogus"), "F1");
    assert_eq!(key_name("F99"), "F1");
}
