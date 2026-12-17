use nc_plugin_sdk::ItemKind;
use nc_plugin_sdk::system::registry::kinds;

use super::*;

/// The handlers find the items by their numbers.
#[test]
fn the_items_stand_where_the_handlers_look() {
    let new = value_dialog(None, (kinds::SZ, Shape::Text), "");
    let kind = |dialog: &Dialog, at: usize| dialog.items[at].kind;
    assert_eq!(kind(&new, NAME), ItemKind::Edit);
    assert_eq!(kind(&new, KIND), ItemKind::List);
    assert_eq!(kind(&new, VALUE), ItemKind::Edit);
    assert_eq!(new.items[HINT].text, hint(Shape::Text));
    assert!(new.items[VALUE_OK].default);
    assert!(new.items[NAME].focus && !new.items[NAME].disabled);
    let paths = Paths::new(Path::new(r"C:\x"), "a.reg");
    let copy = copy_dialog(&paths, false, false);
    assert_eq!(kind(&copy, PATH), ItemKind::Edit);
    assert_eq!(kind(&copy, AS_REG), ItemKind::Check);
    assert!(copy.items[COPY_OK].default);
}

#[test]
fn a_value_that_is_there_keeps_its_name_and_type() {
    let dialog = value_dialog(Some("n"), (kinds::DWORD, Shape::Number), "7");
    assert_eq!(dialog.items[NAME].text, "n");
    assert!(dialog.items[NAME].disabled && dialog.items[KIND].disabled);
    assert_eq!(dialog.items[KIND].lines, ["REG_DWORD"]);
    assert_eq!(dialog.items[VALUE].text, "7");
    assert!(dialog.items[VALUE].focus);
    assert_eq!(dialog.items[HINT].text, hint(Shape::Number));
}

/// The list's lines are the types in their own order: the line chosen is the type's number in them.
#[test]
fn a_new_values_types_are_the_lists_lines() {
    let dialog = value_dialog(None, (kinds::SZ, Shape::Text), "");
    let lines = &dialog.items[KIND].lines;
    assert_eq!(lines.len(), COMMON_KINDS);
    for (line, (_, name)) in lines.iter().zip(KINDS) {
        assert_eq!(line, name);
    }
}

#[test]
fn a_key_goes_into_a_reg_file_only() {
    let paths = Paths::new(Path::new(r"C:\x"), "a.reg");
    let keys = copy_dialog(&paths, true, true);
    assert_eq!(keys.items[PATH].text, r"C:\x\a.reg");
    assert_eq!(
        (keys.items[AS_REG].state, keys.items[AS_REG].disabled),
        (1, true)
    );
    let values = copy_dialog(&paths, false, false);
    assert_eq!(values.items[PATH].text, r"C:\x");
    assert_eq!(
        (values.items[AS_REG].state, values.items[AS_REG].disabled),
        (0, false)
    );
    assert_ne!(keys.title, values.title);
}
