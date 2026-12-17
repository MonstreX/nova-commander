use nc_plugin_sdk::system::registry::{Root, kinds};

use super::*;
use crate::store::tests::{Own, STORE};

#[test]
fn the_panels_own_modes() {
    let modes = modes();
    let own: Vec<usize> = (0..10).filter(|at| modes[*at].is_some()).collect();
    assert_eq!(own, [3, 6, 7]);
    for mode in modes.into_iter().flatten() {
        let columns = mode.columns.split(',').count();
        assert_eq!(columns, mode.widths.split(',').count());
        assert_eq!(columns, mode.titles.len());
    }
}

#[test]
fn nothing_is_changed_at_the_top() {
    assert_eq!(key_at("/").unwrap_err().kind, ErrorKind::Unsupported);
    assert_eq!(key_at("/none").unwrap_err().kind, ErrorKind::NotFound);
    let (place, name) = entry_at("/HKEY_CURRENT_USER/Software/x").unwrap();
    assert_eq!(place, Place::new(Root::CurrentUser, "Software"));
    assert_eq!(name, "x");
    assert!(entry_at("/HKEY_CURRENT_USER").is_err());
}

#[test]
fn a_command_goes_to_a_key_or_onto_a_value() {
    let own = Own::new("lib-start");
    own.set("", "a/b", kinds::SZ, &[]);
    let key = start(STORE, &own.0).unwrap();
    assert_eq!((key.folder, key.cursor), (own.0.folder(), None));
    let value = start(STORE, &own.0.join("a/b")).unwrap();
    assert_eq!(value.folder, own.0.folder());
    assert_eq!(value.cursor.as_deref(), Some("a\u{2215}b"));
    let missing = start(STORE, &own.0.join("none")).unwrap_err();
    assert_eq!(missing.kind, ErrorKind::NotFound);
}

#[test]
fn the_reg_files_name_offered() {
    let place = Place::new(Root::CurrentUser, r"Software\x");
    let name = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(ToString::to_string).collect();
        reg_name(&place, &names)
    };
    assert_eq!(name(&["a:b"]), "a_b.reg");
    assert_eq!(name(&["a", "b"]), "x.reg");
    let root = Place::new(Root::CurrentUser, "");
    let both = ["a".to_string(), "b".to_string()];
    assert_eq!(reg_name(&root, &both), "HKEY_CURRENT_USER.reg");
}

#[test]
fn what_the_user_left_is_no_failure() {
    assert_eq!(left_alone::<u32>(Err(work::cancelled())), Ok(0));
    assert!(left_alone::<u32>(Err(no_key("x"))).is_err());
    assert_eq!(left_alone(Ok(7)), Ok(7));
}
