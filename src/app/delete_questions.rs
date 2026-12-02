//! The questions FAR asks during a deletion (`delete.cpp`'s warning messages): a folder that is
//! not empty, a read-only file, an error, a bin that cannot take it; their texts and buttons.

use super::*;

/// FAR's questions during a deletion, as its warning messages; each button's reply in order.
pub(super) fn question_dialog(question: &Question) -> (Form, Vec<Reply>) {
    if let Question::Elevate { path, verb } = question {
        return (
            elevation_question::form(path, *verb),
            vec![Reply::once(Answer::Elevate), Reply::once(Answer::Skip)],
        );
    }
    let (title, text, error) = question_text(question);
    // As FAR's `Message` with an error: the system's text last, under a separator.
    let mut lines: Vec<Line> = text.into_iter().map(Line::Centered).collect();
    if let Some(error) = error {
        lines.extend([Line::Separator, Line::Wrapped(error)]);
    }
    let buttons = question_buttons(question);
    let labels: Vec<&str> = buttons.iter().map(|(label, _)| *label).collect();
    let mut form = message_form(title, &lines, &labels).warning();
    if matches!(
        question,
        Question::Error { .. } | Question::CannotTrash { .. }
    ) {
        form = form.with_copy_button();
    }
    (form, buttons.into_iter().map(|(_, reply)| reply).collect())
}

/// The title, the lines and the system's error text of a question.
pub(super) fn question_text(question: &Question) -> (&'static str, Vec<String>, Option<String>) {
    match question {
        Question::NotEmpty { path, mode } => {
            let text = if *mode == Mode::Trash {
                msg!(
                    DeleteFolderToBin,
                    "The following folder will be moved to the {0}:"
                )
                .fill(&[&bin_name()])
            } else {
                msg!(DeleteFolderConfirm, "The following folder will be deleted:").to_string()
            };
            (
                msg!(DeleteFolderTitle, "Delete folder").text(),
                vec![text, path.to_string()],
                None,
            )
        }
        Question::Elevate { .. } => (msg!(AccessDenied, "Access denied").text(), Vec::new(), None),
        Question::ReadOnly { path } => (
            msg!(Warning, "Warning").text(),
            vec![
                msg!(DeleteRO, "The file is read only").to_string(),
                path.to_string(),
                msg!(AskDeleteRO, "Do you wish to delete it?").to_string(),
            ],
            None,
        ),
        Question::CannotTrash {
            path,
            folder,
            message,
        } => (
            msg!(Error, "Error").text(),
            vec![
                cannot(true, *folder),
                quote_outer_space(&path.to_string()),
                msg!(TryToDeletePermanently, "Try to delete it permanently?").to_string(),
            ],
            Some(message.clone()),
        ),
        Question::Error {
            path,
            folder,
            message,
            held,
            ..
        } => {
            let mut lines = vec![cannot(false, *folder), path.to_string()];
            lines.extend(held.iter().cloned());
            (msg!(Error, "Error").text(), lines, Some(message.clone()))
        }
    }
}

/// FAR's buttons of a question, each with its reply.
pub(super) fn question_buttons(question: &Question) -> Vec<(&'static str, Reply)> {
    let delete = Reply::once(Answer::Delete);
    let all = Reply::always(Answer::Delete);
    let skip = Reply::once(Answer::Skip);
    let skip_all = Reply::always(Answer::Skip);
    let cancel = Reply::once(Answer::Cancel);
    let delete_label = msg!(DeleteFileDelete, "&Delete").text();
    let all_label = msg!(DeleteFileAll, "&All").text();
    let skip_label = msg!(DeleteFileSkip, "&Skip").text();
    let skip_all_label = msg!(DeleteFileSkipAll, "S&kip all").text();
    let cancel_label = msg!(DeleteFileCancel, "&Cancel").text();
    match question {
        Question::NotEmpty { mode, .. } => {
            let first = if *mode == Mode::Trash {
                msg!(DeleteRecycle, "Move").text()
            } else {
                delete_label
            };
            vec![
                (first, delete),
                (all_label, all),
                (skip_label, skip),
                (cancel_label, cancel),
            ]
        }
        // `question_dialog` makes this one's form itself.
        Question::Elevate { .. } => Vec::new(),
        Question::ReadOnly { .. } => vec![
            (delete_label, delete),
            (all_label, all),
            (skip_label, skip),
            (skip_all_label, skip_all),
            (cancel_label, cancel),
        ],
        Question::CannotTrash { .. } => vec![
            (delete_label, delete),
            (skip_label, skip),
            (skip_all_label, skip_all),
            (cancel_label, cancel),
        ],
        Question::Error { .. } => vec![
            (
                msg!(DeleteRetry, "&Retry").text(),
                Reply::once(Answer::Retry),
            ),
            // Its own key: in Russian "Повторить" takes П (L4).
            (msg!(DeleteErrorSkip, "&Skip").text(), skip),
            (skip_all_label, skip_all),
            (cancel_label, cancel),
        ],
    }
}

/// "Cannot delete the file", "Cannot move folder to the Recycle Bin" (FAR's wording): `to_bin` the
/// move to the bin, else the deletion.
pub(super) fn cannot(to_bin: bool, folder: bool) -> String {
    match (to_bin, folder) {
        (false, true) => msg!(CannotDeleteFolder, "Cannot delete the folder").to_string(),
        (false, false) => msg!(CannotDeleteFile, "Cannot delete the file").to_string(),
        (true, true) => {
            msg!(CannotMoveFolderToBin, "Cannot move folder to the {0}").fill(&[&bin_name()])
        }
        (true, false) => {
            msg!(CannotMoveFileToBin, "Cannot move file to the {0}").fill(&[&bin_name()])
        }
    }
}

/// The bin's name as the sentences take it ("to the Recycle Bin"; Russian "в Корзину").
pub(super) fn bin_name() -> &'static str {
    if crate::platform::files::TRASH_NAME == "Trash" {
        msg!(TrashTo, "Trash").text()
    } else {
        msg!(RecycleBinTo, "Recycle Bin").text()
    }
}

/// "file", "files", "files" (Russian: "файл", "файла", "файлов").
pub(super) const FILE_FORMS: [Msg; 3] = [
    msg!(DeleteFile1, "file"),
    msg!(DeleteFile2, "files"),
    msg!(DeleteFile5, "files"),
];
pub(super) const FOLDER_FORMS: [Msg; 3] = [
    msg!(DeleteFolder1, "folder"),
    msg!(DeleteFolder2, "folders"),
    msg!(DeleteFolder5, "folders"),
];
pub(super) const BYTE_FORMS: [Msg; 3] = [
    msg!(SizeByte1, "byte"),
    msg!(SizeByte2, "bytes"),
    msg!(SizeByte5, "bytes"),
];
