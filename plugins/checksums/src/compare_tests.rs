use nc_plugin_sdk::{ItemKind, Value};

use super::*;

#[test]
fn the_dialog_offers_three_sums_and_gives_back_its_choice() {
    let shown = dialog(Algorithm::Md5, true);
    assert_eq!(shown.items[item::SUM].kind, ItemKind::List);
    assert_eq!(shown.items[item::SUM].lines, ["CRC32", "SHA1", "SHA-256"]);
    assert_eq!(shown.items[item::SUM].state, 0, "MD5 is not offered");
    assert_eq!(shown.items[item::RECURSIVE].kind, ItemKind::Check);
    assert_eq!(shown.items[item::RUN].kind, ItemKind::Button);
    let chosen = dialog(Algorithm::Sha256, false);
    assert_eq!(chosen.items[item::SUM].state, 2);
    let values = (chosen.items.iter())
        .map(|item| Value {
            state: item.state,
            text: item.text.clone(),
        })
        .collect();
    let run = Closed {
        button: Some(item::RUN),
        values,
    };
    assert_eq!(from_dialog(&run), Some((Algorithm::Sha256, false)));
    let cancel = Closed {
        button: Some(item::RUN + 1),
        ..run
    };
    assert_eq!(from_dialog(&cancel), None);
}

#[test]
fn the_clipboards_first_word_is_its_sum() {
    assert_eq!(clipboard_sum("  ABCDEF12 \r\n"), "ABCDEF12");
    assert_eq!(
        clipboard_sum("abc123  file.iso"),
        "abc123",
        "sha256sum's line"
    );
    assert_eq!(clipboard_sum("   "), "");
}
