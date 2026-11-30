use super::*;

#[test]
fn a_text_goes_into_a_bstr_and_back_whole() {
    let text = "Архив \u{1F600} a.txt";
    let bstr = new_bstr(text);
    assert!(!bstr.is_null());
    assert_eq!(
        bstr_bytes(bstr).len(),
        wide(text).len() * size_of::<Wide>(),
        "its byte length before it"
    );
    assert_eq!(
        // SAFETY: the `BSTR` just made ends with its NUL.
        unsafe { wide_text(bstr) },
        text,
        "NUL-terminated as well"
    );
    assert_eq!(take_bstr(bstr).as_deref(), Some(text), "read and freed");
    assert_eq!(take_bstr(std::ptr::null_mut()), None);
}

#[test]
fn an_empty_bstr_is_no_null() {
    let bstr = new_bstr("");
    assert!(!bstr.is_null());
    assert!(bstr_bytes(bstr).is_empty());
    assert_eq!(take_bstr(bstr).as_deref(), Some(""));
}

#[test]
fn the_librarys_characters_are_the_systems_wchar_t() {
    let units = wide_z("aé");
    assert_eq!(units.last(), Some(&0));
    assert_eq!(text_of(&units[..units.len() - 1]), "aé");
    #[cfg(windows)]
    assert_eq!(wide("\u{1F600}").len(), 2, "UTF-16: a pair");
    #[cfg(not(windows))]
    assert_eq!(wide("\u{1F600}").len(), 1, "UTF-32: one");
}
