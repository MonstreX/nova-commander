use super::*;

/// A disk's folder as the system writes one.
const WORK: &str = if cfg!(windows) { r"C:\work" } else { "/work" };

fn transfer(upload: bool, names: &[&str]) -> TransferRequest {
    TransferRequest {
        instance: "sftp-1".to_string(),
        folder: "/home/u".to_string(),
        names: names.iter().map(|name| name.to_string()).collect(),
        disk: WORK.to_string(),
        upload,
        moving: false,
    }
}

/// Review R1v.7: the program's Confirmations reach a plugin's copy as they reach the copy dialog's.
#[test]
fn a_plugins_copy_follows_the_confirmations() {
    let request = || request_of("netway", &transfer(false, &["a.txt"])).unwrap();
    let mut confirm = crate::settings::confirmations::TransferConfirmations::default();
    let asked = confirmed(request(), confirm, true);
    assert_eq!((asked.existing, asked.ask_read_only), (Existing::Ask, true));
    confirm.copy = false;
    let unasked = confirmed(request(), confirm, false);
    assert_eq!(
        (unasked.existing, unasked.ask_read_only),
        (Existing::Overwrite, false)
    );
}

/// Down: the panel's entries into the disk's folder; up: the disk's entries into the panel's folder;
/// "." and ".." and empty names are no sources.
#[test]
fn a_plugins_copy_becomes_the_programs_request() {
    let down = request_of("netway", &transfer(false, &["a.txt", "..", "", "dir"])).unwrap();
    assert_eq!(
        down.sources,
        [
            VfsPath::in_session("netway", "sftp-1", "/home/u/a.txt"),
            VfsPath::in_session("netway", "sftp-1", "/home/u/dir"),
        ]
    );
    assert_eq!(down.target, VfsPath::local(WORK));
    assert!(!down.move_);
    assert_eq!(down.existing, Existing::Ask);
    let up = request_of(
        "netway",
        &TransferRequest {
            moving: true,
            ..transfer(true, &["b.txt"])
        },
    )
    .unwrap();
    let b = std::path::Path::new(WORK).join("b.txt");
    assert_eq!(up.sources, [VfsPath::local(b)]);
    assert_eq!(
        up.target,
        VfsPath::in_session("netway", "sftp-1", "/home/u")
    );
    assert!(up.move_);
}

/// Nothing to copy, or no disk's folder: no task.
#[test]
fn nothing_named_is_no_task() {
    assert!(request_of("netway", &transfer(false, &[".", ""])).is_none());
    let no_disk = TransferRequest {
        disk: String::new(),
        ..transfer(false, &["a.txt"])
    };
    assert!(request_of("netway", &no_disk).is_none());
}

/// R7 review A4: a name that is not one entry's of its folder, a relative disk folder or a panel name
/// with / or \ is no task - not one source left out, the whole copy refused.
#[test]
fn names_outside_the_folder_a_relative_disk_or_a_bad_panel_are_no_task() {
    // A `\` parts names on Windows only: elsewhere it is a character of one name.
    let outside: &[&str] = if cfg!(windows) {
        &[r"x\..\..\y", "a/b", r"C:\Windows"]
    } else {
        &["x/../../y", "a/b", "/etc"]
    };
    for &name in outside {
        let up = transfer(true, &["b.txt", name]);
        assert!(request_of("netway", &up).is_none(), "{name}");
    }
    let down = transfer(false, &["a.txt", "../etc"]);
    assert!(
        request_of("netway", &down).is_none(),
        "up past the panel's folder"
    );
    let relative = TransferRequest {
        disk: r"work\in".to_string(),
        ..transfer(false, &["a.txt"])
    };
    assert!(request_of("netway", &relative).is_none());
    let bad_panel = TransferRequest {
        instance: r"..\sftp".to_string(),
        ..transfer(false, &["a.txt"])
    };
    assert!(request_of("netway", &bad_panel).is_none());
}
