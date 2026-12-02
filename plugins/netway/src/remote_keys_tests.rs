use super::*;

#[test]
fn the_key_bar_is_netboxs() {
    let keys = keys();
    let label = |key: &str| {
        (keys.iter())
            .find(|each| each.key == key)
            .map(|each| each.label.clone())
    };
    assert_eq!(label("Shift+F5").as_deref(), Some("Duplicate"));
    assert_eq!(label("Shift+F6").as_deref(), Some("MoveTo"));
    assert_eq!(label("Alt+Shift+F6").as_deref(), Some("Rename"));
    assert_eq!(label("Shift+F1").as_deref(), Some(" "), "cleared");
    assert_eq!(label("Ctrl+A").as_deref(), Some(""), "the program's label");
}

#[test]
fn addresses_and_tokens_are_winscps() {
    assert_eq!(token("/a b/c"), "\"/a b/c\" ");
    assert_eq!(token("/abc"), "/abc ");
    assert_eq!(
        crate::remote::session_url("sftp", "user", "host", 22),
        "sftp://user@host"
    );
    assert_eq!(
        crate::remote::session_url("scp", "u", "::1", 2222),
        "scp://u@[::1]:2222"
    );
    assert_eq!(same(&[Some(1), Some(1)]), Some(1));
    assert_eq!(same(&[Some(1), Some(2)]), None);
    assert_eq!(same(&[None]), None);
}

#[test]
fn the_commands_menus_places_name_the_items_matched() {
    let places = [
        (item::ATTRIBUTES, "View/change file attributes"),
        (item::LINK, "Create/edit link"),
        (item::APPLY, "Apply command"),
        (item::SYNCHRONIZE, "Synchronize"),
        (item::KEEP_UP, "Keep Remote Directory Up To Date"),
        (item::COMPARE, "Compare directories"),
        (item::CHECKSUM, "Calculate checksum"),
        (item::INFORMATION, "Server and protocol information"),
        (item::EDIT_HISTORY, "Edit history"),
        (item::BOOKMARK, "Add bookmark"),
        (item::OPEN_DIRECTORY, "Open directory"),
        (item::PROFILES, "Location Profiles"),
        (item::HOME, "Home directory"),
        (item::BROWSING, "Synchronize browsing"),
        (item::CONFIGURE, "Configure"),
        (item::URL, "Generate URL"),
        (item::CLEANUP, "Cleanup Configuration"),
    ];
    let items = commands_items(false, false);
    // Each item's name without its hot key's mark and the key named after it.
    let names: Vec<String> = (items.iter())
        .map(|item| {
            item.text
                .replace('&', "")
                .split("  ")
                .next()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    for (place, name) in places {
        assert_eq!(names[place], name, "the item at {place}");
    }
    assert_eq!(items.len(), item::CLEANUP + 1);
}
