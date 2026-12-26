//! FAR's questions during a copy or move, as warning dialogs: "File already exists" (`copy.cpp`,
//! `WarnCopyDlg`), the read-only file, the low-space warning (ADR-0009 §5) and the error with Retry.
//! Each button carries the reply it gives.

use super::delete::{Line, message_form};
use super::elevation_question;
use super::form::{Control, Form, Item};
use crate::jobs::transfer::{Answer, FileFacts, Question, Reply};
use crate::lang::msg;
use crate::platform;
use crate::vfs::VfsPath;

/// FAR's `DlgW` for these dialogs.
const WIDTH: u16 = 76;
/// The text width inside the box: from column 5 to `DlgW - 6`.
const TEXT_WIDTH: usize = WIDTH as usize - 10;
/// "Remember choice" in the question about an existing file.
const REMEMBER: usize = 6;

/// The question's dialog, the reply of each button in order, and the item that turns a reply into
/// one for the rest of the operation.
pub struct QuestionDialog {
    pub form: Form,
    pub replies: Vec<Reply>,
    pub remember: Option<usize>,
}

pub fn question_dialog(question: &Question) -> QuestionDialog {
    match question {
        Question::Exists {
            source,
            target,
            append,
            ..
        } => exists(source, target, *append),
        Question::ReadOnly { target } => read_only(target),
        Question::DeleteReadOnly { source } => delete_read_only(source),
        Question::Decrypt { source } => decrypt(source),
        Question::LowSpace {
            target,
            new_size,
            old_size,
            free,
        } => low_space(target, [new_size, old_size, free]),
        Question::Elevate { path, verb } => QuestionDialog {
            form: elevation_question::form(path, *verb),
            replies: vec![Reply::once(Answer::Elevate), Reply::once(Answer::Skip)],
            remember: Some(elevation_question::FOR_ALL),
        },
        Question::Error {
            path,
            message: text,
            held,
            retry,
        } => error(path, text, held, *retry),
    }
}

fn skip() -> (&'static str, Reply) {
    (msg!(CopySkip, "&Skip").text(), Reply::once(Answer::Skip))
}

fn skip_all() -> (&'static str, Reply) {
    (
        msg!(CopySkipAll, "S&kip all").text(),
        Reply::always(Answer::Skip),
    )
}

fn cancel() -> (&'static str, Reply) {
    (
        msg!(CopyCancel, "&Cancel").text(),
        Reply::once(Answer::Cancel),
    )
}

/// FAR's read-only target: overwrite it, all of them, skip, cancel.
fn read_only(target: &VfsPath) -> QuestionDialog {
    let lines = [
        msg!(CopyFileRO, "The file is read only").to_string(),
        target.to_string(),
        msg!(EditOvr, "Do you wish to overwrite it?").to_string(),
    ];
    let buttons = [
        (
            msg!(CopyOverwrite, "&Overwrite").text(),
            Reply::once(Answer::Overwrite),
        ),
        (
            msg!(CopyDeleteAllRO, "&All").text(),
            Reply::always(Answer::Overwrite),
        ),
        skip(),
        skip_all(),
        cancel(),
    ];
    message(msg!(Warning, "Warning").text(), &lines, &buttons)
}

/// FAR's `DeleteAfterMove`: a moved read-only source - delete it, all of them, skip, skip all, cancel.
fn delete_read_only(source: &VfsPath) -> QuestionDialog {
    let lines = [
        msg!(CopyFileRO, "The file is read only").to_string(),
        source.to_string(),
        msg!(CopyAskDelete, "Do you wish to delete it?").to_string(),
    ];
    let buttons = [
        (
            msg!(CopyDeleteRO, "&Delete").text(),
            Reply::once(Answer::Overwrite),
        ),
        (
            msg!(CopyDeleteAllRO, "&All").text(),
            Reply::always(Answer::Overwrite),
        ),
        skip(),
        skip_all(),
        cancel(),
    ];
    message(msg!(Warning, "Warning").text(), &lines, &buttons)
}

/// FAR's `MCopyEncryptWarn`: an encrypted file the target cannot keep so - decrypt it, all of them,
/// skip, skip all, cancel.
fn decrypt(source: &VfsPath) -> QuestionDialog {
    let lines = [
        msg!(CopyEncryptWarn1, "The file").to_string(),
        format!("\"{source}\""),
        msg!(
            CopyEncryptWarn2,
            "cannot be copied or moved without losing its encryption."
        )
        .to_string(),
    ];
    let buttons = [
        (
            msg!(CopyDecrypt, "&Decrypt").text(),
            Reply::once(Answer::Overwrite),
        ),
        (
            msg!(CopyDecryptAll, "Decrypt &all").text(),
            Reply::always(Answer::Overwrite),
        ),
        skip(),
        skip_all(),
        cancel(),
    ];
    message(msg!(Warning, "Warning").text(), &lines, &buttons)
}

/// ADR-0009 §5: too little room to overwrite safely - in place, all in place, skip, cancel.
fn low_space(target: &VfsPath, [new_size, old_size, free]: [&u64; 3]) -> QuestionDialog {
    let lines = [
        msg!(
            CopyNotEnoughFreeSpaceTo,
            "Not enough free space to overwrite safely"
        )
        .to_string(),
        target.to_string(),
        msg!(
            CopyNoRoomSizes,
            "New: {0} bytes, existing: {1} bytes, free: {2} bytes"
        )
        .fill(&[new_size, old_size, free]),
        msg!(
            CopyOverwriteInPlaceIfThe,
            "Overwrite in place? If the copy fails, the old file is lost."
        )
        .to_string(),
    ];
    let buttons = [
        (
            msg!(CopyInPlace, "&In place").text(),
            Reply::once(Answer::InPlace),
        ),
        (
            msg!(CopyAllInPlace, "&All in place").text(),
            Reply::always(Answer::InPlace),
        ),
        skip(),
        cancel(),
    ];
    message(msg!(Warning, "Warning").text(), &lines, &buttons)
}

/// An error: Retry when it may help, skip, skip all, cancel; the system's text last (FAR's `Message`).
fn error(path: &VfsPath, text: &str, held: &[String], retry: bool) -> QuestionDialog {
    let mut buttons = vec![skip(), skip_all(), cancel()];
    if retry {
        buttons.insert(
            0,
            (msg!(CopyRetry, "&Retry").text(), Reply::once(Answer::Retry)),
        );
    }
    // FAR's `Message` with an error: the system's text last, under a separator, wrapped.
    let mut lines = vec![Line::Centered(path.to_string())];
    lines.extend(held.iter().cloned().map(Line::Centered));
    lines.extend([Line::Separator, Line::Wrapped(text.to_string())]);
    let labels: Vec<&str> = buttons.iter().map(|(label, _)| *label).collect();
    let form = message_form(msg!(Error, "Error").text(), &lines, &labels);
    QuestionDialog {
        form: form.warning().with_copy_button(),
        replies: buttons.into_iter().map(|(_, reply)| reply).collect(),
        remember: None,
    }
}

/// The reply for the pressed button (its item index), or Cancel for Esc.
pub fn reply_for(dialog: (&Form, &[Reply], Option<usize>), button: Option<usize>) -> Reply {
    let (form, replies, remember) = dialog;
    let first_button = form
        .items
        .iter()
        .position(|item| matches!(item.control, Control::Button { .. }))
        .unwrap_or(form.items.len());
    let Some(mut reply) = button
        .and_then(|index| index.checked_sub(first_button))
        .and_then(|position| replies.get(position).cloned())
    else {
        return Reply::once(Answer::Cancel);
    };
    if remember.is_some_and(|index| form.is_checked(index)) {
        reply.for_all = true;
    }
    reply
}

/// FAR's "File already exists": the name, both files' size and time, "Remember choice"; no Append
/// for a link (FAR hides it).
fn exists(source: &FileFacts, target: &FileFacts, append: bool) -> QuestionDialog {
    let text = |s: String| Control::Label(s);
    let button = |label: &str, default| Control::Button {
        label: label.to_string(),
        default,
    };
    let title = msg!(CopyFileExist, "File already exists").text();
    let mut items = vec![
        Item::new(centered(title), 2, text(title.to_string())),
        Item::new(5, 3, text(fit_path(&target.path))),
        Item::new(0, 4, Control::Separator),
        Item::new(
            5,
            5,
            text(facts_line(msg!(CopySourceLabel, "New").text(), source)),
        ),
        Item::new(
            5,
            6,
            text(facts_line(msg!(CopyDestLabel, "Existing").text(), target)),
        ),
        Item::new(0, 7, Control::Separator),
        Item::new(
            5,
            8,
            Control::Check {
                label: msg!(CopyRememberChoice, "&Remember choice").to_string(),
                checked: false,
            },
        ),
        Item::new(0, 9, Control::Separator),
        Item::new(
            0,
            10,
            button(msg!(CopyOverwrite, "&Overwrite").text(), true),
        ),
        Item::new(0, 10, button(msg!(CopySkip, "&Skip").text(), false)),
        Item::new(0, 10, button(msg!(CopyRename, "R&ename").text(), false)),
        Item::new(0, 10, button(msg!(CopyAppend, "A&ppend").text(), false)),
        Item::new(0, 10, button(msg!(CopyCancel, "&Cancel").text(), false)),
    ];
    let mut replies = vec![
        Answer::Overwrite,
        Answer::Skip,
        Answer::Rename,
        Answer::Append,
        Answer::Cancel,
    ];
    if !append {
        items.retain(
            |item| !matches!(&item.control, Control::Button { label, .. } if label == msg!(CopyAppend, "A&ppend").text()),
        );
        replies.retain(|answer| *answer != Answer::Append);
    }
    QuestionDialog {
        form: Form::new(msg!(Warning, "Warning").text(), WIDTH, 13, items).warning(),
        replies: replies.into_iter().map(Reply::once).collect(),
        remember: Some(REMEMBER),
    }
}

/// FAR's "Rename" after the question's Rename (`GetString` with `FIB_BUTTONS | FIB_CHECKBOX`): the
/// free name in the line, "Remember choice", OK and Cancel.
pub fn rename_form(free: &VfsPath) -> Form {
    let mut input = super::line_input::LineInput::with_text(&free.to_string());
    input.select_all();
    let button = |label: &str, default| Control::Button {
        label: label.to_string(),
        default,
    };
    let remember = Control::Check {
        label: msg!(CopyRememberChoice, "&Remember choice").to_string(),
        checked: false,
    };
    let items = vec![
        Item::new(
            5,
            2,
            Control::Text(msg!(CopyRenameText, "&New name:").to_string()),
        ),
        Item::new(5, 3, Control::Edit(input)).wide(66),
        Item::new(0, 4, Control::Separator),
        Item::new(5, 5, remember),
        Item::new(0, 6, Control::Separator),
        Item::new(0, 7, button(msg!(Ok, "OK").text(), true)),
        Item::new(0, 7, button(msg!(Cancel, "Cancel").text(), false)),
    ];
    Form::new(msg!(CopyRenameTitle, "Rename").text(), WIDTH, 10, items)
}

/// The items of [`rename_form`].
pub const RENAME_LINE: usize = 1;
pub const RENAME_REMEMBER: usize = 3;
pub const RENAME_OK: usize = 5;

/// FAR's `{:26} {:20} {date} {time}` line.
fn facts_line(label: &str, facts: &FileFacts) -> String {
    let (date, time) = facts
        .modified
        .map(|time| platform::locale::date_time(time, false, 8))
        .unwrap_or_default();
    format!("{label:26} {:20} {date} {time}", facts.size)
}

/// FAR's `Message` with the warning colours: centred lines, a separator, the buttons.
fn message(title: &str, lines: &[String], buttons: &[(&str, Reply)]) -> QuestionDialog {
    let rows = u16::try_from(lines.len()).unwrap_or(0);
    let mut items: Vec<Item> = lines
        .iter()
        .zip(2u16..)
        .map(|(line, y)| {
            let line = fit_text(line);
            Item::new(centered(&line), y, Control::Label(line))
        })
        .collect();
    items.push(Item::new(0, 2 + rows, Control::Separator));
    items.extend(buttons.iter().enumerate().map(|(index, (label, _))| {
        Item::new(
            0,
            3 + rows,
            Control::Button {
                label: (*label).to_string(),
                default: index == 0,
            },
        )
    }));
    QuestionDialog {
        form: Form::new(title, WIDTH, rows + 6, items).warning(),
        replies: buttons.iter().map(|(_, reply)| reply.clone()).collect(),
        remember: None,
    }
}

/// The column that centres `text` in the box.
fn centered(text: &str) -> u16 {
    let length = text.chars().count().min(TEXT_WIDTH);
    u16::try_from(5 + (TEXT_WIDTH - length) / 2).unwrap_or(5)
}

fn fit_path(path: &VfsPath) -> String {
    fit_text(&path.to_string())
}

/// Cuts a long line in the middle (FAR's `truncate_center`).
fn fit_text(text: &str) -> String {
    crate::app::text_cut::truncate_center(text, TEXT_WIDTH)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(path: &str, size: u64) -> FileFacts {
        FileFacts {
            path: VfsPath::local(path),
            size,
            modified: None,
        }
    }

    #[test]
    fn the_exists_question_answers_by_button_and_remember_choice() {
        let mut dialog = question_dialog(&Question::Exists {
            source: facts("C:\\a\\x.txt", 10),
            target: facts("D:\\x.txt", 7),
            append: true,
            free: VfsPath::local("D:\\x (2).txt"),
        });
        assert!(dialog.form.warning);
        assert_eq!(dialog.form.focus, REMEMBER, "FAR focuses Remember choice");
        let skip = 9;
        let reply = |dialog: &QuestionDialog, button| {
            reply_for((&dialog.form, &dialog.replies, dialog.remember), button)
        };
        assert_eq!(reply(&dialog, Some(skip)), Reply::once(Answer::Skip));
        if let Control::Check { checked, .. } = &mut dialog.form.items[REMEMBER].control {
            *checked = true;
        }
        assert_eq!(reply(&dialog, Some(skip)), Reply::always(Answer::Skip));
        assert_eq!(reply(&dialog, None), Reply::once(Answer::Cancel));
        assert!(
            matches!(&dialog.form.items[4].control, Control::Label(line) if line.starts_with("Existing") && line.contains(" 7"))
        );
    }

    #[test]
    fn the_error_question_offers_retry_only_when_it_can_help() {
        let question = |retry| Question::Error {
            path: VfsPath::local("D:\\x"),
            message: "access denied".to_string(),
            held: Vec::new(),
            retry,
        };
        let with = question_dialog(&question(true));
        let without = question_dialog(&question(false));
        assert_eq!(with.replies[0], Reply::once(Answer::Retry));
        assert_eq!(without.replies[0], Reply::once(Answer::Skip));
        assert_eq!(without.replies.len(), 3);
    }

    #[test]
    fn the_error_question_names_who_holds_the_file() {
        let dialog = question_dialog(&Question::Error {
            path: VfsPath::local("D:\\x"),
            message: "in use".to_string(),
            held: vec![
                "Object is being opened in:".to_string(),
                "a.exe (PID 1)".to_string(),
            ],
            retry: true,
        });
        let labels: Vec<&str> = dialog
            .form
            .items
            .iter()
            .filter_map(|item| match &item.control {
                Control::Label(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            [
                "D:\\x",
                "Object is being opened in:",
                "a.exe (PID 1)",
                "in use"
            ]
        );
    }

    #[test]
    fn the_exists_question_for_a_link_has_no_append() {
        let dialog = question_dialog(&Question::Exists {
            source: facts("C:\\a\\x.txt", 10),
            target: facts("D:\\x.txt", 7),
            append: false,
            free: VfsPath::local("D:\\x (2).txt"),
        });
        let labels: Vec<&str> = (dialog.form.items.iter())
            .filter_map(|item| match &item.control {
                Control::Button { label, .. } => Some(label.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["&Overwrite", "&Skip", "R&ename", "&Cancel"]);
        let cancel = dialog.form.items.len() - 1;
        let reply = reply_for(
            (&dialog.form, &dialog.replies, dialog.remember),
            Some(cancel),
        );
        assert_eq!(reply, Reply::once(Answer::Cancel));
    }

    #[test]
    fn long_paths_are_cut_in_the_middle() {
        let long = format!("C:\\{}\\end.txt", "x".repeat(100));
        let cut = fit_text(&long);
        assert_eq!(cut.chars().count(), TEXT_WIDTH);
        assert!(cut.starts_with("C:\\x") && cut.ends_with("end.txt") && cut.contains('…'));
    }
}
