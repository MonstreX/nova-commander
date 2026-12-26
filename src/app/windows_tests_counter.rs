//! FAR's `ShowScreensCount`: the windows behind the panels counted for the left panel's corner.

use super::*;

#[test]
fn the_screens_counter_is_far_s_viewers_plus_editors() {
    let (_temp, mut app, a, b) = two_files();
    assert_eq!(
        app.screens_counter(true),
        None,
        "nothing behind: no counter"
    );
    app.view_file(&a, false);
    settle(&mut app);
    assert_eq!(app.screens_counter(false).as_deref(), Some("[1]"));
    app.edit_file(&b, false);
    settle(&mut app);
    ctrl_tab(&mut app);
    assert_eq!(front(&app), "Panels");
    assert_eq!(
        app.screens_counter(false).as_deref(),
        Some("[1+1]"),
        "the editors after a plus"
    );
    assert_eq!(
        app.screens_counter(true).as_deref(),
        Some("[1+1]"),
        "no dialogs: none after a comma"
    );
}

/// The review of U18: a task going on is one of FAR's dialogs behind, after the comma; one ended and
/// still listed is not.
#[test]
fn a_task_counts_among_the_dialogs_only_while_it_goes_on() {
    let (temp, mut app, a, _) = two_files();
    let target = temp.path().join("to");
    std::fs::create_dir(&target).unwrap();
    app.tasks.keep_done = Duration::from_secs(600);
    app.tasks.add(crate::jobs::transfer::Request {
        sources: vec![crate::vfs::VfsPath::local(&a)],
        target: crate::vfs::VfsPath::local(&target),
        target_is: crate::jobs::transfer::TargetIs::AsFound,
        move_: false,
        existing: crate::jobs::transfer::Existing::Ask,
        ask_read_only: true,
        keep: crate::jobs::transfer::Keep::default(),
        link: None,
        retrying: Vec::new(),
        transfer_settings: None,
        filter: None,
    });
    assert_eq!(app.screens_counter(true).as_deref(), Some("[0,1]"));
    assert_eq!(app.screens_counter(false), None, "no dialogs asked for");
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.tasks.active() > 0 {
        assert!(Instant::now() < deadline, "the copy did not end");
        app.tasks.pump(Instant::now());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.tasks.len(), 1, "the ended task still listed");
    assert_eq!(app.screens_counter(true), None);
}
