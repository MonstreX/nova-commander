use nc_plugin_sdk::PanelItem;

use super::*;

#[test]
fn validate_is_offered_for_one_file_only() {
    let mut tail = Vec::new();
    if cfg!(windows) {
        tail.extend([None, Some(Command::VerifySignature)]);
    }
    tail.extend([None, Some(Command::Benchmark)]);
    let with = |head: &[Command]| -> Vec<Option<Command>> {
        head.iter()
            .copied()
            .map(Some)
            .chain(tail.iter().copied())
            .collect()
    };
    assert_eq!(
        menu_commands(false),
        with(&[Command::Generate, Command::ComparePanels])
    );
    assert_eq!(
        menu_commands(true),
        with(&[
            Command::Generate,
            Command::ComparePanels,
            Command::Validate,
            Command::ValidateParams,
            Command::CompareClipboard,
        ])
    );
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("list.md5");
    std::fs::write(&file, b"").unwrap();
    let item = |path: &Path, folder: bool| PanelItem {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        folder,
        path: Some(path.to_string_lossy().into_owned()),
        ..PanelItem::default()
    };
    assert_eq!(one_file(&[item(&file, false)]), Some(file.clone()));
    assert_eq!(one_file(&[item(temp.path(), true)]), None, "a folder");
    assert_eq!(
        one_file(&[item(&file, false), item(&file, false)]),
        None,
        "two"
    );
    assert_eq!(one_file(&[]), None);
}

#[test]
fn the_prefixs_text_is_a_path_under_the_folder() {
    let folder = Path::new("work");
    assert_eq!(
        command_path(" \"my list.md5\" ", Some(folder)),
        folder.join("my list.md5")
    );
    assert_eq!(command_path("a.md5", None), PathBuf::from("a.md5"));
    let whole = std::env::temp_dir().join("a.md5");
    assert_eq!(
        command_path(&whole.to_string_lossy(), Some(folder)),
        whole,
        "a whole path as it is"
    );
}
