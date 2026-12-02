use super::*;

fn item(path: &Path, folder: bool) -> PanelItem {
    PanelItem {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        folder,
        path: Some(path.to_string_lossy().into_owned()),
        ..PanelItem::default()
    }
}

#[test]
fn files_and_folders_files_are_named_from_the_panels_folder() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("one.txt"), b"12").unwrap();
    std::fs::create_dir_all(root.join("dir").join("deep")).unwrap();
    std::fs::write(root.join("dir").join("b.txt"), b"123").unwrap();
    std::fs::write(root.join("dir").join("a.txt"), b"1").unwrap();
    std::fs::write(root.join("dir").join("deep").join("c.txt"), b"").unwrap();
    let parent = PanelItem {
        name: "..".to_string(),
        parent: true,
        folder: true,
        ..PanelItem::default()
    };
    let items = [
        parent,
        item(&root.join("one.txt"), false),
        item(&root.join("dir"), true),
    ];
    let found = targets(&items, true, &|| false).unwrap();
    let shown: Vec<(&str, u64)> = (found.iter())
        .map(|target| (target.shown.as_str(), target.size))
        .collect();
    let sep = MAIN_SEPARATOR;
    assert_eq!(
        shown,
        [
            ("one.txt", 2),
            (format!("dir{sep}a.txt").as_str(), 1),
            (format!("dir{sep}b.txt").as_str(), 3),
            (format!("dir{sep}deep{sep}c.txt").as_str(), 0),
        ]
    );
    assert_eq!(found[1].path, root.join("dir").join("a.txt"));
    let flat = targets(&items, false, &|| false).unwrap();
    assert_eq!(flat.len(), 1, "folders only when recursive");
    assert_eq!(targets(&items, true, &|| true), None, "stopped");
    let no_file = PanelItem {
        name: "remote".to_string(),
        ..PanelItem::default()
    };
    assert!(targets(&[no_file], true, &|| false).unwrap().is_empty());
}

#[test]
fn a_long_path_is_shortened_in_its_middle() {
    assert_eq!(shortened("short", 20), "short");
    let path = r"C:\folder\sub\deeper\file.txt";
    let cut = shortened(path, 20);
    assert_eq!(cut.chars().count(), 20);
    assert!(
        cut.starts_with(r"C:\...") && cut.ends_with("file.txt"),
        "{cut}"
    );
    let plain = shortened(&"x".repeat(30), 10);
    assert_eq!(plain, format!("...{}", "x".repeat(7)));
}
