use super::*;

#[test]
fn the_value_column_in_the_medium_full_and_description_modes() {
    let modes = modes();
    assert_eq!(modes.len(), 10);
    let columns: Vec<Option<&str>> = (modes.iter())
        .map(|mode| mode.as_ref().map(|mode| mode.columns.as_str()))
        .collect();
    let own = |columns| Some(columns);
    assert_eq!(
        columns,
        [
            None,
            None,
            own("N,Z"),
            own("N,S,Z"),
            None,
            None,
            own("N,Z"),
            own("N,S,Z"),
            None,
            None
        ]
    );
    let full = modes[3].as_ref().unwrap();
    let titles: Vec<_> = full.titles.iter().flatten().map(String::as_str).collect();
    assert_eq!(titles, ["Name", "Size", "Value"]);
    let medium = modes[2].as_ref().unwrap();
    assert_eq!(medium.titles.len(), 2);
}

#[test]
fn a_document_is_titled_by_its_file_name() {
    let path = std::env::temp_dir().join("data.json");
    assert_eq!(file_title(&path), "data.json");
    assert_eq!(clipboard_title(), "clipboard");
    assert_eq!(not_open().kind, ErrorKind::NotFound);
}
