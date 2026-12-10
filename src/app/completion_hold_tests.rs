//! U10e: a list coming up waits for the disk (the hold); the disk's lines kept from the line before
//! give way to the disk's answer, unless a line chosen meanwhile is not in it.

use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use super::*;

/// A list of `items` for `typed`, `title` its first source's, no look under way, not held.
fn completion(typed: &str, title: &'static str, items: Vec<Item>) -> Completion {
    Completion {
        items,
        selected: 0,
        title,
        typed: typed.to_string(),
        job: None,
        top: std::cell::Cell::new(0),
        hold: None,
    }
}

fn line(text: &str, from_history: bool) -> Item {
    Item::Text {
        text: text.to_string(),
        from_history,
    }
}

/// The look under way for what is typed replaced by one that answers only when told: what tells it.
fn pending_look(app: &mut App) -> Sender<Vec<Group>> {
    let (send, found) = mpsc::channel();
    let completion = app.completion.as_mut().unwrap();
    completion.job = Some(Job {
        typed: completion.typed.clone(),
        found,
    });
    send
}

fn answer(title: Msg, items: &[&str]) -> Vec<Group> {
    vec![Group {
        title: title.text(),
        items: items.iter().map(ToString::to_string).collect(),
    }]
}

fn hold_until(app: &mut App, until: Instant) {
    app.completion.as_mut().unwrap().hold = Some(until);
}

/// The disk's lines that still begin as the line does, quotes and case aside, under the disk's title;
/// the history's lines are not the disk's.
#[test]
fn the_disks_lines_kept_are_those_that_still_fit() {
    let old = || {
        completion(
            "zz",
            "History",
            vec![
                Item::Typed,
                line("zzold", true),
                Item::Group("Environment"),
                line("\"zz a.txt\"", false),
                line("ZZB.txt", false),
                line("yy.txt", false),
            ],
        )
    };
    let kept = |typed: &str| old().disk_lines(typed);
    let owned = |lines: &[&str]| lines.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(
        kept("zz"),
        ("Environment", owned(&["\"zz a.txt\"", "ZZB.txt"]))
    );
    assert_eq!(
        kept("zzb"),
        ("Environment", owned(&["ZZB.txt"])),
        "case aside"
    );
    assert_eq!(
        kept("zz a"),
        ("Environment", owned(&["\"zz a.txt\""])),
        "the line's quotes aside"
    );
    assert_eq!(
        kept("\"zzb"),
        ("Environment", owned(&["ZZB.txt"])),
        "the typed quote aside"
    );
    assert_eq!(kept("zzold"), ("Environment", owned(&[])));
    let alone = completion("zz", "Files", vec![Item::Typed, line("zzvar", false)]);
    assert_eq!(
        alone.disk_lines("zz"),
        ("Files", owned(&["zzvar"])),
        "no titled line: the list's title is the disk's"
    );
}

/// A list coming up is not shown while the disk is asked; once the hold is over the history comes up
/// without it (drawn anew once), and the disk's answer joins it later.
#[test]
fn a_list_coming_up_waits_for_the_disk_until_the_hold_ends() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.push_history("zzone");
    app.push_history("zztwo");
    type_text(&mut app, "zz");
    let disk = pending_look(&mut app);
    hold_until(&mut app, Instant::now() + Duration::from_secs(3600));

    assert!(!app.completion_shown(), "held while the disk is asked");
    assert!(!app.pump_completion(), "nothing new to draw");
    assert!(!app.completion_shown());

    hold_until(&mut app, Instant::now());
    assert!(app.pump_completion(), "the hold over: drawn anew");
    assert!(app.completion_shown(), "the history without the disk");
    assert_eq!(texts(&app), ["zztwo", "zzone"]);
    assert!(!app.pump_completion(), "drawn anew once");

    disk.send(answer(FILES, &["zzfile"])).unwrap();
    assert!(app.pump_completion());
    assert_eq!(texts(&app), ["zztwo", "zzone", "zzfile"]);
    assert!(app.completion_shown());
}

/// The disk answering within the hold: the list comes up whole at once.
#[test]
fn a_disk_answering_within_the_hold_brings_the_list_up_whole() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.push_history("zzone");
    type_text(&mut app, "zz");
    let disk = pending_look(&mut app);
    hold_until(&mut app, Instant::now() + Duration::from_secs(3600));

    disk.send(answer(FILES, &["zzfile"])).unwrap();

    assert!(app.pump_completion());
    assert!(app.completion_shown());
    assert_eq!(texts(&app), ["zzone", "zzfile"]);
}

/// A list already up is not held at the next key: it stays up while the disk is asked again.
#[test]
fn a_list_up_stays_up_at_the_next_key() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.push_history("zztwo");
    app.push_history("zzthree");
    type_text(&mut app, "zz");
    settled(&mut app);
    assert!(app.completion_shown());

    type_text(&mut app, "t");

    assert!(
        app.completion.as_ref().unwrap().job.is_some(),
        "the disk asked again"
    );
    assert!(app.completion_shown(), "not held");
    assert_eq!(texts(&app), ["zzthree", "zztwo"]);
}

/// A line chosen meanwhile that the disk's answer has: the choice follows it to its new place.
#[test]
fn a_line_chosen_meanwhile_is_followed_into_the_disks_answer() {
    let temp = tempfile::tempdir().unwrap();
    for name in ["zzab1", "zzab2", "zzc"] {
        std::fs::write(temp.path().join(name), "").unwrap();
    }
    let mut app = app_in(temp.path());
    type_text(&mut app, "zz");
    settled(&mut app);
    type_text(&mut app, "a");
    let disk = pending_look(&mut app);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.command_line.text(), "zzab2");

    disk.send(answer(FILES, &["zzab0", "zzab1", "zzab2"]))
        .unwrap();
    assert!(app.pump_completion());

    assert_eq!(texts(&app), ["zzab0", "zzab1", "zzab2"]);
    let completion = app.completion.as_ref().unwrap();
    assert_eq!(completion.items[completion.selected], line("zzab2", false));
    assert_eq!(app.command_line.text(), "zzab2");
    press(&mut app, KeyCode::Up);
    assert_eq!(app.command_line.text(), "zzab1", "moving on from it");
}

/// A line chosen meanwhile that the disk's answer lacks: the kept lines and their title stay, the
/// choice on it.
#[test]
fn a_line_chosen_meanwhile_and_not_in_the_answer_keeps_the_list() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.command_line.set("zzab1");
    let mut kept = completion(
        "zza",
        "Files",
        vec![Item::Typed, line("zzab1", false), line("zzab2", false)],
    );
    kept.selected = 1;
    app.completion = Some(kept);
    let disk = pending_look(&mut app);

    disk.send(answer(ENVIRONMENT, &["zzab2"])).unwrap();
    assert!(app.pump_completion());

    let completion = app.completion.as_ref().unwrap();
    assert_eq!(texts(&app), ["zzab1", "zzab2"]);
    assert_eq!(completion.selected, 1);
    assert_eq!(completion.title, "Files");
    assert!(!completion.items.contains(&Item::Group("Environment")));
    assert_eq!(app.command_line.text(), "zzab1");
}
