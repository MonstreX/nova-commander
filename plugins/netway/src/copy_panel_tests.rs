use super::*;

/// A typed server folder: absolute as it is, relative from the panel's, without its trailing `/`.
#[test]
fn a_typed_remote_folder_is_resolved() {
    assert_eq!(remote_folder("/srv/", "/home"), "/srv");
    assert_eq!(remote_folder("docs/", "/home"), "/home/docs");
    assert_eq!(remote_folder("/", "/home"), "/");
}

/// F5 / F6 out of a connected panel are the program's (ADR-0037, U5e): asked of NetWay they are
/// refused as unsupported; the viewer's, the editor's, the quick view's and Find file's copies are not.
#[test]
fn only_the_viewers_and_the_editors_copies_come_out_of_netway() {
    let f5 = GetMode::default();
    assert!(!its_own_get(f5), "F5");
    let silent = GetMode { silent: true, ..f5 };
    assert!(!its_own_get(silent), "silent alone is still F5");
    let top_level = GetMode {
        top_level: true,
        ..f5
    };
    assert!(!its_own_get(top_level));
    for own in [
        GetMode {
            view: true,
            ..silent
        },
        GetMode {
            edit: true,
            ..silent
        },
        GetMode {
            quick_view: true,
            ..f5
        },
        GetMode { find: true, ..f5 },
    ] {
        assert!(its_own_get(own), "{own:?}");
    }
    assert_eq!(by_the_program().kind, ErrorKind::Unsupported);
    assert_eq!(
        by_the_program().message,
        "The program copies the files of a connected session"
    );
}

/// Into a connected panel only the editor's copy goes through NetWay; F5 / F6 are the program's.
#[test]
fn only_the_editors_copy_goes_into_netway() {
    assert!(!its_own_put(GetMode::default()), "F5");
    let view = GetMode {
        view: true,
        silent: true,
        ..GetMode::default()
    };
    assert!(!its_own_put(view));
    let edit = GetMode {
        edit: true,
        ..GetMode::default()
    };
    assert!(its_own_put(edit));
    for other in [
        GetMode {
            quick_view: true,
            ..GetMode::default()
        },
        GetMode {
            find: true,
            ..GetMode::default()
        },
        GetMode {
            top_level: true,
            silent: true,
            ..GetMode::default()
        },
    ] {
        assert!(!its_own_put(other), "{other:?}");
    }
}
