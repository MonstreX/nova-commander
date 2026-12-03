//! What the editing dialogs read without the program.

use super::*;

#[test]
fn the_headers_update_is_read_as_dbase_keeps_it() {
    assert_eq!(read_update("03/12/2026"), Some([126, 12, 3]));
    assert_eq!(read_update("1/1/1900"), Some([0, 1, 1]));
    assert_eq!(read_update("01/01/1899"), None);
    assert_eq!(read_update("xx/01/2000"), None);
    assert_eq!(read_update("01/01"), None);
}

#[test]
fn a_dates_mask_in_fars_digits() {
    let formats = crate::value::Formats::default();
    assert_eq!(mask_of(&formats.date), "99/99/9999");
    assert_eq!(mask_of(&formats.time), "99/99/9999-99:99:99");
}
