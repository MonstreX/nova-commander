use super::*;
use nc_plugin_sdk::{ItemKind, Value};

fn closed(dialog: &Dialog, button: usize, change: &[(usize, Value)]) -> Closed {
    let mut values: Vec<Value> = (dialog.items.iter())
        .map(|item| Value {
            state: item.state,
            text: item.text.clone(),
        })
        .collect();
    for (at, value) in change {
        values[*at] = value.clone();
    }
    Closed {
        button: Some(button),
        values,
    }
}

#[test]
fn the_dialogs_items_are_where_their_indexes_say() {
    let dialog = dialog(&Settings::default());
    let kind = |at: usize| dialog.items[at].kind;
    assert_eq!(kind(item::ALGORITHM), ItemKind::List);
    assert_eq!(kind(item::OUTPUT), ItemKind::List);
    assert_eq!(kind(item::PAGE), ItemKind::List);
    assert_eq!(kind(item::PREFIX), ItemKind::Edit);
    for check in [
        item::REMEMBER,
        item::USE_PREFIX,
        item::CONFIRM_ABORT,
        item::CLEAR_SELECTION,
        item::AUTO_EXTENSION,
        item::UPPERCASE,
    ] {
        assert_eq!(kind(check), ItemKind::Check, "{check}");
    }
    assert_eq!(kind(item::OK), ItemKind::Button);
    assert_eq!(dialog.items[item::ALGORITHM].state, 1, "MD5 by default");
    assert_eq!(dialog.items[item::PREFIX].text, "check");
}

#[test]
fn ok_gives_the_dialogs_values_and_cancel_none() {
    let old = Settings::default();
    let dialog = dialog(&old);
    let state = |state| Value {
        state,
        text: String::new(),
    };
    let text = |text: &str| Value {
        state: 0,
        text: text.to_string(),
    };
    let changes = [
        (item::ALGORITHM, state(3)),
        (item::OUTPUT, state(3)),
        (item::PAGE, state(2)),
        (item::UPPERCASE, state(1)),
        (item::CONFIRM_ABORT, state(0)),
        (item::PREFIX, text(" hash ")),
    ];
    let new = from_dialog(&old, &closed(&dialog, item::OK, &changes)).unwrap();
    assert_eq!(new.algorithm, Algorithm::Sha256);
    assert_eq!(new.output, Output::Display);
    assert_eq!(new.page, ListPage::Oem);
    assert!(new.uppercase && !new.confirm_abort);
    assert_eq!(new.prefix, "hash");
    assert_eq!(new.compare_algorithm, old.compare_algorithm, "not in it");
    let emptied = [(item::PREFIX, text("  "))];
    let new = from_dialog(&old, &closed(&dialog, item::OK, &emptied)).unwrap();
    assert_eq!(new.prefix, "check", "an empty prefix keeps the old one");
    assert_eq!(from_dialog(&old, &closed(&dialog, item::OK + 1, &[])), None);
}

#[test]
fn the_prefix_is_offered_only_when_used() {
    let mut settings = Settings::default();
    assert_eq!(settings.prefixes(), ["check"]);
    settings.use_prefix = false;
    assert!(settings.prefixes().is_empty());
    assert_eq!(nth(&OUTPUTS, 9), Output::Single, "out of range: the first");
    assert_eq!(nth(&PAGES, -1), ListPage::Utf8);
    assert_eq!(ListPage::Utf8.host_page(), None);
    assert_eq!(ListPage::Oem.host_page(), Some(CodePage::Oem));
}
