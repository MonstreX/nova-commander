use nc_plugin_sdk::{ItemKind, PanelItem, Value};

use super::*;

fn panel_item(name: &str) -> PanelItem {
    PanelItem {
        name: name.to_string(),
        ..PanelItem::default()
    }
}

#[test]
fn the_list_is_named_after_the_one_item_or_the_folder() {
    let settings = Settings::default();
    let folder = &Path::new("work").join("photos");
    let one = Params::first(&settings, &[panel_item("a.jpg")], folder);
    assert_eq!(one.name, "a.jpg.md5");
    assert_eq!(
        (one.algorithm, one.output),
        (Algorithm::Md5, Output::Single)
    );
    assert!(one.recursive && !one.absolute);
    let two = [panel_item("a.jpg"), panel_item("b.jpg")];
    assert_eq!(Params::first(&settings, &two, folder).name, "photos.md5");
    let plain = Settings {
        auto_extension: false,
        ..Settings::default()
    };
    assert_eq!(Params::first(&plain, &two, folder).name, "photos");
}

#[test]
fn another_sum_changes_only_a_sums_own_extension() {
    assert_eq!(
        renamed("photos.md5", Algorithm::Sha256).as_deref(),
        Some("photos.sha256")
    );
    assert_eq!(
        renamed("a.sfv", Algorithm::Sha3_512).as_deref(),
        Some("a.sha3")
    );
    assert_eq!(renamed("mine.txt", Algorithm::Sha1), None, "the user's own");
    assert_eq!(renamed("photos.md5", Algorithm::Md5), None, "the same");
    assert_eq!(renamed("photos", Algorithm::Md5), None);
}

#[test]
fn the_dialog_gives_back_what_it_shows() {
    let params = Params {
        algorithm: Algorithm::Sha512,
        output: Output::Folders,
        name: "list.sha512".to_string(),
        recursive: false,
        absolute: true,
        page: ListPage::Ansi,
    };
    let dialog = params.dialog();
    assert_eq!(dialog.items[item::NAME].kind, ItemKind::Edit);
    assert_eq!(dialog.items[item::RUN].kind, ItemKind::Button);
    assert_eq!(dialog.items[item::PAGE].kind, ItemKind::List);
    assert_eq!(dialog.items[item::DISPLAY].kind, ItemKind::Radio);
    assert_eq!(dialog.items[item::FIRST_SUM + 5].kind, ItemKind::Radio);
    let values = (dialog.items.iter())
        .map(|item| Value {
            state: item.state,
            text: item.text.clone(),
        })
        .collect();
    let run = Closed {
        button: Some(item::RUN),
        values,
    };
    assert_eq!(Params::from_dialog(&run), Some(params));
    let cancel = Closed {
        button: Some(item::RUN + 1),
        ..run
    };
    assert_eq!(Params::from_dialog(&cancel), None);
}
