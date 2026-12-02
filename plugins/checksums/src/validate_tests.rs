use nc_plugin_sdk::{ItemKind, Value};

use super::*;

#[test]
fn a_lists_names_are_found_under_its_folder() {
    let folder = Path::new("lists");
    assert_eq!(place_of(folder, "a.txt"), folder.join("a.txt"));
    assert_eq!(
        place_of(folder, r"sub\deep/b.txt"),
        folder.join("sub").join("deep").join("b.txt"),
        "either separator"
    );
    assert_eq!(place_of(folder, "./c.txt"), folder.join("c.txt"));
    let whole = std::env::temp_dir().join("x.bin");
    let text = whole.to_string_lossy().into_owned();
    assert_eq!(place_of(folder, &text), whole, "a whole path as it is");
    assert_eq!(
        place_of(folder, r"\\server\share\f"),
        PathBuf::from(r"\\server\share\f")
    );
}

#[test]
fn the_results_list_the_mismatched_then_the_missing() {
    let found = Found {
        mismatched: vec!["a.txt".to_string(), r"sub\b.txt".to_string()],
        missing: vec!["gone.txt".to_string()],
        skipped: 0,
    };
    assert_eq!(
        result_lines(&found),
        [
            "Mismatched Files (2)",
            "  a.txt",
            r"  sub\b.txt",
            "Missing Files (1)",
            "  gone.txt"
        ]
    );
    let only_missing = Found {
        missing: vec!["x".to_string()],
        ..Found::default()
    };
    assert_eq!(result_lines(&only_missing), ["Missing Files (1)", "  x"]);
}

#[test]
fn the_parameters_dialog_gives_back_what_it_shows() {
    let options = Options {
        page: ListPage::Oem,
        ignore_missing: true,
        stop_on_first: false,
    };
    let dialog = options.dialog();
    assert_eq!(dialog.items[item::PAGE].kind, ItemKind::List);
    assert_eq!(dialog.items[item::IGNORE_MISSING].kind, ItemKind::Check);
    assert_eq!(dialog.items[item::STOP_ON_FIRST].kind, ItemKind::Check);
    assert_eq!(dialog.items[item::RUN].kind, ItemKind::Button);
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
    assert_eq!(Options::from_dialog(&run), Some(options));
    let cancel = Closed {
        button: Some(item::RUN + 1),
        ..run
    };
    assert_eq!(Options::from_dialog(&cancel), None);
    assert_eq!(
        Options::of(&Settings::default()),
        Options {
            page: ListPage::Utf8,
            ignore_missing: false,
            stop_on_first: false,
        }
    );
}
