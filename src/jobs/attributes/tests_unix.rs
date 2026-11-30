//! far2l's changes of one object (`unix_changes`): its order, the bits left as each object has them,
//! what is given only when it differs.

use std::time::{Duration, UNIX_EPOCH};

use super::{Change, UnixRequest, unix_changes};
use crate::platform::files::{Attributes, FileProperties, FileTimes, FsFlags, UnixFacts};

fn properties(mode: u32, flags: Option<FsFlags>) -> FileProperties {
    FileProperties {
        attributes: Attributes::from_mode(0o100_000 | mode, false, false, false),
        times: FileTimes::default(),
        owner: Some("ann".to_string()),
        link: None,
        names: Vec::new(),
        name_count: 1,
        unix: Some(UnixFacts {
            mode,
            uid: 1000,
            gid: 100,
            group: Some("users".to_string()),
            flags,
        }),
    }
}

#[test]
fn far2l_s_order_is_owner_group_times_mode_then_flags() {
    let request = UnixRequest {
        set_mode: 0o4000,
        clear_mode: 0o022,
        group: "staff".to_string(),
        immutable: Some(true),
        append: Some(false),
    };
    let later = UNIX_EPOCH + Duration::from_secs(1_000);
    let planned = unix_changes(
        &properties(0o666, Some(FsFlags::default())),
        "bob",
        &request,
        |row, _| (row == 0).then_some(later),
    );
    assert_eq!(
        planned,
        [
            Change::Owner("bob".to_string()),
            Change::Group("staff".to_string()),
            Change::Times(FileTimes {
                modified: Some(later),
                ..FileTimes::default()
            }),
            Change::Mode(0o4644),
            Change::Immutable(true),
        ],
        "append is off already"
    );
}

#[test]
fn what_is_as_wanted_or_left_unknown_is_not_changed() {
    let request = UnixRequest {
        set_mode: 0o600,
        group: "users".to_string(),
        ..UnixRequest::default()
    };
    let planned = unix_changes(&properties(0o640, None), "ann", &request, |_, own| own);
    assert_eq!(
        planned,
        [],
        "the bits set are set, the rest `[?]`; owner and group the same"
    );
}

#[test]
fn an_object_inside_a_folder_takes_its_mode_from_the_listing_and_flags_unread_are_given() {
    let mut inside = properties(0o755, None);
    inside.unix = None;
    inside.owner = None;
    let request = UnixRequest {
        clear_mode: 0o055,
        append: Some(false),
        ..UnixRequest::default()
    };
    let planned = unix_changes(&inside, "", &request, |_, own| own);
    assert_eq!(planned, [Change::Mode(0o700), Change::Append(false)]);
}
