//! FAR's copy, move and link dialogs: their lines, targets and items.

use super::*;
use crate::app::form::Control;

#[test]
fn several_destinations_split_outside_quotes() {
    assert_eq!(
        split_targets(r#"D:\a; "E:\b,c" ,F:\d;"#),
        ["D:\\a", "E:\\b,c", "F:\\d"]
    );
    assert_eq!(unquote(r#""E:\b;c""#), "E:\\b;c");
}

/// Windows' own behaviour (its drives, cmd, names and links): not Linux's.
#[cfg(windows)]
#[test]
fn a_name_that_ends_with_a_space_keeps_it_through_the_line() {
    let sources = [VfsPath::local("C:\\work\\a ")];
    for move_ in [false, true] {
        let line = initial_target(&sources, "C:\\work", "C:\\work", move_);
        assert_eq!(line, "\"a \"");
        assert_eq!(unquote(&line), "a ");
        assert_eq!(split_targets(&line), ["a "]);
    }
    assert_eq!(unquote("  a  "), "a");
    assert_eq!(
        unquote("\"abc"),
        "abc",
        "a stray quote is no part of a name"
    );
    assert_eq!(split_targets(" a ; \" b \" ,, c d "), ["a", " b ", "c d"]);
}

/// Windows' own behaviour (its drives, cmd, names and links): not Linux's.
#[cfg(windows)]
#[test]
fn the_target_is_the_other_folder_or_the_name_itself_and_quoted_when_it_has_separators() {
    let sources = [VfsPath::local("C:\\work\\a.txt")];
    let here = "C:\\work";
    assert_eq!(initial_target(&sources, here, "D:\\x", false), "D:\\x\\");
    assert_eq!(initial_target(&sources, here, "C:\\WORK", false), "a.txt");
    assert_eq!(
        initial_target(&sources, here, "probe://one/docs", false),
        "probe://one/docs/",
        "a plugin's panel: its own separator"
    );
    assert_eq!(
        initial_target(&sources, here, "probe://one/", false),
        "probe://one/"
    );
    assert_eq!(
        initial_target(&sources, here, "D:\\a;b", false),
        "\"D:\\a;b\\\""
    );
    assert_eq!(initial_target(&sources, here, "D:\\a;b", true), "D:\\a;b\\");
}

#[test]
fn the_dialogs_answers_say_what_to_keep() {
    let mut form = transfer_form("", "D:\\", false);
    for item in &mut form.items {
        if let Control::Radio { checked, .. } = &mut item.control {
            *checked = false;
        }
    }
    let check = |form: &mut Form, index: usize| match &mut form.items[index].control {
        Control::Radio { checked, .. } | Control::Check { checked, .. } => *checked = true,
        // far2l's "With symlinks": "Always copy target file".
        Control::DropDown { chosen, .. } => *chosen = 2,
        _ => panic!("not a box"),
    };
    check(&mut form, SECURITY_INHERIT);
    check(&mut form, PRESERVE_TIMESTAMPS);
    check(&mut form, LINK_CONTENTS);
    check(&mut form, VERIFY);

    let keep = TransferAnswers::from_form(&form, Operation::Copy).keep();

    assert_eq!(keep.rights, Rights::Inherit);
    assert!(keep.timestamps && keep.link_contents && keep.verify);
    assert!(!keep.smart_links);
}

/// Review of the Linux implementation D5: far2l's "With symlinks" list where FAR's check box is, the
/// smart line first; its title after the other items, so their places stay.
#[test]
fn the_links_choice_is_far2l_s_list_on_unix() {
    let mut form = transfer_form("", "D:\\", false);
    let smart = crate::platform::files::LINK_COPY_CHOICE;
    let Some(Control::DropDown { lines, chosen, .. }) = form.control(LINK_CONTENTS) else {
        assert!(!smart, "FAR's check box on Windows only");
        return;
    };
    assert_eq!(*chosen, 1);
    assert_eq!(lines.len(), 3);
    assert!(matches!(
        form.items.last().map(|item| &item.control),
        Some(Control::Text(title)) if title == "With symlinks:"
    ));
    let answers = TransferAnswers::from_form(&form, Operation::Copy);
    assert!(answers.smart_links && !answers.link_contents, "smart");
    if let Some(Control::DropDown { chosen, .. }) = form.control_mut(LINK_CONTENTS) {
        *chosen = 0;
    }
    let keep = TransferAnswers::from_form(&form, Operation::Copy).keep();
    assert!(!keep.smart_links && !keep.link_contents, "always a link");
    // far2l's `HowCopySymlink`: the line as last left opens the next dialog.
    super::links::choose_link_line(&mut form, 2);
    assert_eq!(super::links::link_line(&form), Some(2));
    super::links::choose_link_line(&mut form, 9);
    assert_eq!(
        super::links::link_line(&form),
        Some(2),
        "a line past the list"
    );
}

#[test]
fn the_dialog_has_fars_items_and_the_target_is_selected() {
    let form = transfer_form("Copy \"a\" t&o:", "D:\\", false);
    assert_eq!(form.focus, TARGET);
    let Some(Control::Edit(input)) = form.control(TARGET) else {
        panic!("the target line");
    };
    assert_eq!(input.selected_text().as_deref(), Some("D:\\"));
    assert!(matches!(
        form.control(COPY_BUTTON),
        Some(Control::Button { default: true, .. })
    ));
    let answers = TransferAnswers::from_form(&form, Operation::Copy);
    assert_eq!(
        answers,
        TransferAnswers {
            targets: vec!["D:\\".to_string()],
            existing: 0,
            ask_read_only: true,
            security: 0,
            preserve_timestamps: false,
            link_contents: false,
            smart_links: crate::platform::files::LINK_COPY_CHOICE,
            verify: false,
            link: None,
            use_filter: false,
            transfer_settings: None,
        }
    );
    let keep = Keep {
        smart_links: crate::platform::files::LINK_COPY_CHOICE,
        ..Keep::default()
    };
    assert_eq!(answers.keep(), keep);
    assert!(matches!(
        form.control(VERIFY),
        Some(Control::Check { label, checked: false }) if label == "&Verify the copies"
    ));
    let moving = transfer_form("", "D:\\", true);
    assert!(
        moving.items[MULTIPLE_TARGETS].disabled,
        "several destinations: copy only"
    );
    assert_eq!(moving.title, "Rename/Move");
}

/// Windows' own behaviour (its drives, cmd, names and links): not Linux's.
#[cfg(windows)]
#[test]
fn the_link_dialog_has_fars_items() {
    let sources = [VfsPath::local("C:\\work\\a.txt")];
    let form = link_form(&prompt(&sources, Operation::Link, false), "D:\\x\\", true);
    assert_eq!(form.title, "Link");
    assert_eq!(form.height, LINK_HEIGHT);
    assert!(matches!(
        form.control(0),
        Some(Control::Text(text)) if text == "Create link to \"a.txt\" &in:"
    ));
    assert!(matches!(
        form.control(LINK_BUTTON),
        Some(Control::Button { label, default: true }) if label == "Create &link"
    ));
    assert!(matches!(
        form.control(LINK_MULTIPLE_TARGETS),
        Some(Control::Check { label, .. }) if label == "Process &multiple destinations"
    ));
}

#[test]
fn the_link_type_starts_on_hard_links_for_files_and_on_junctions_for_folders() {
    let sources = [VfsPath::local("C:\\work\\a.txt")];
    let form = link_form("", "D:\\x\\", true);
    let answers = TransferAnswers::from_form(&form, Operation::Link);
    // far2l's: hard or symbolic, symbolic first whatever is linked (review of the Linux
    // implementation D6).
    let (files, folders) = if crate::platform::files::WINDOWS_LINK_KINDS {
        (NewLink::Hard, NewLink::Junction)
    } else {
        (NewLink::Symbolic, NewLink::Symbolic)
    };
    assert_eq!(answers.link, Some(files));
    assert_eq!(answers.targets, ["D:\\x\\"]);
    assert_eq!(answers.keep(), Keep::default());
    let lines = link_types()
        .iter()
        .map(|(line, _)| *line)
        .collect::<Vec<_>>();
    if !crate::platform::files::WINDOWS_LINK_KINDS {
        assert_eq!(lines, ["&hard link", "&symbolic link"]);
    }

    let folder_form = link_form("", "D:\\x\\", false);
    let answers = TransferAnswers::from_form(&folder_form, Operation::Link);
    assert_eq!(answers.link, Some(folders), "folders alone");
    assert_eq!(
        prompt(
            &[sources[0].clone(), sources[0].clone()],
            Operation::Link,
            false
        ),
        "Create links to 2 items &in:"
    );
}

#[test]
fn a_tree_s_long_path_is_cut_where_far_s_line_ends() {
    let long = format!(r"R:\{}", "folder\\".repeat(20));
    let line = prompt(&[VfsPath::local(&long)], Operation::Copy, true);
    // FAR: 67 columns inside the box, the name 56 of them (`&` draws nothing).
    assert_eq!(line.chars().count() - 1, 67, "{line}");
    assert!(line.starts_with(r#"Copy "R:\folder\"#) && line.ends_with("\u{2026}\" t&o:"));
    let short = prompt(&[VfsPath::local(r"R:\a")], Operation::Copy, true);
    assert_eq!(short, r#"Copy "R:\a" t&o:"#);
}

/// What of `form` passes its frame or runs into the next item on its row: its labels' ends against the
/// frame (`width - 5`) and against the next placed item (FAR's dialogs of a longer language, L4).
fn fit_failures(form: &crate::app::form::Form) -> Vec<String> {
    use crate::app::form::{Item, shown_width};
    let label_end = |item: &Item| -> Option<u16> {
        let (prefix, label) = match &item.control {
            Control::Text(text) => (0, text.as_str()),
            Control::Check { label, .. }
            | Control::Radio { label, .. }
            | Control::Tristate { label, .. } => (4, label.as_str()),
            _ => return None,
        };
        Some(item.x + prefix + shown_width(label))
    };
    let shown: Vec<&Item> = (form.items.iter())
        .filter(|item| !item.hidden && item.x > 0)
        .collect();
    let mut failures = Vec::new();
    for item in &shown {
        let Some(end) = label_end(item) else {
            continue;
        };
        if end > form.width.saturating_sub(5) {
            failures.push(format!("past the frame: {:?}", item.control));
        }
        let next = (shown.iter())
            .filter(|other| other.y == item.y && other.x > item.x)
            .min_by_key(|other| other.x);
        if let Some(next) = next
            && end >= next.x
        {
            failures.push(format!("into the next: {:?}", item.control));
        }
    }
    failures
}

/// L4: the copy and move dialogs and the elevation question laid out in Russian (the program's own
/// language file) keep their labels inside the frame and apart.
#[test]
fn the_dialogs_fit_their_russian_labels() {
    let settings = tempfile::tempdir().unwrap();
    let place = crate::lang::Place {
        program: (std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")).join("lang"),
        settings: settings.path().to_path_buf(),
    };
    let chosen = crate::lang::start("Russian", "Russian", place, "en");
    assert_eq!(chosen.main, "Russian");
    for move_ in [false, true] {
        let form = super::forms::transfer_form("Копировать:", r"C:\", move_);
        assert_eq!(fit_failures(&form), Vec::<String>::new(), "move: {move_}");
    }
    let path = VfsPath::local(r"C:\a.txt");
    let form = crate::app::elevation_question::form(&path, crate::jobs::elevation::Verb::Move);
    assert_eq!(
        fit_failures(&form),
        Vec::<String>::new(),
        "the elevation question"
    );
    crate::lang::choose_main("English").unwrap();
}
