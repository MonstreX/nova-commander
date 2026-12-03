//! LookDBF's export and import dialogs through the program's: F9's (`Export`, then `ExpTxt` /
//! `ExpHtm` / `ExpDbf` and `ShowExpMsg`), Shift+F9's file name (`Import`).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use nc_plugin_sdk::{ButtonSet, CodePage, Dialog, DialogItem, Host, Message, Reply, msg};

use crate::dates::DateFormat;
use crate::export::{self, Export, Form};
use crate::look::Look;
use crate::window::error;

/// The sort's directions, as LookDBF lists them.
const DIRECTIONS: [&str; 2] = ["0 → 99", "99 → 0"];

/// The fields a sort may use: the shown ones but memos, pictures and the system field (their
/// indexes in the table, their names).
fn sort_fields(look: &Look) -> Vec<(usize, String)> {
    (0..look.columns.shown.len())
        .filter_map(|column| {
            let field = look.field_of(column)?;
            let index = look.fields.get(look.columns.shown[column].field).copied()?;
            (!matches!(field.kind, b'M' | b'G' | b'P' | b'0' | b'#'))
                .then(|| (index, look.text(&look.columns.shown[column].name)))
        })
        .collect()
}

/// `name` beside the table when it has no folder of its own.
fn beside(look: &Look, name: &str) -> PathBuf {
    let path = PathBuf::from(name);
    match Path::new(&look.name).parent() {
        Some(folder) if path.is_relative() => folder.join(path),
        _ => path,
    }
}

/// The export's dialog items: what the file is, what goes into it, how it is sorted.
fn export_items(export: &Export, fields: &[(usize, String)]) -> Vec<DialogItem> {
    let forms = [".txt", ".htm", ".dbf"];
    let form = Form::ALL
        .iter()
        .position(|&f| f == export.form)
        .unwrap_or(0);
    let codings = [msg!(ExOriginal, "Original").text(), "<<DOS>>", "<<Win>>"];
    let mut items = vec![
        DialogItem::text(msg!(ExName, "File name").text()),
        DialogItem::edit(&export.file)
            .history("LookDBFfiles", false)
            .width(32)
            .focus(),
        DialogItem::list(&forms, form).width(6).same_row(),
        DialogItem::list(&codings, export.coding)
            .width(10)
            .same_row(),
        DialogItem::separator(),
        DialogItem::check(msg!(ExHead, "Save field names").text(), export.heads),
        DialogItem::check(msg!(ExActual, "Actual records only").text(), export.actual),
        DialogItem::check(msg!(ExSpace, "Save spaces").text(), export.spaces),
        DialogItem::check(msg!(ExSep, "Separator").text(), export.separator),
        DialogItem::fixed("XX", &export.sep).same_row(),
        DialogItem::check(msg!(FileType, "File type").text(), export.file_type),
        DialogItem::fixed("HH", &export.kind).same_row(),
        DialogItem::text(&format!("{} D (Date)", msg!(ExFormat, "Format").text())),
        DialogItem::edit(&export.formats.date.source())
            .width(26)
            .same_row(),
        DialogItem::text(&format!("{} T (DateTime)", msg!(ExFormat, "Format").text())),
        DialogItem::edit(&export.formats.time.source())
            .width(26)
            .same_row(),
    ];
    let mut names: Vec<&str> = vec!["N/A"];
    names.extend(fields.iter().map(|(_, name)| name.as_str()));
    for key in 0..3 {
        let (chosen, descending) = export.sort.get(key).map_or((0, false), |&(field, down)| {
            let at = fields
                .iter()
                .position(|(f, _)| *f == field)
                .map_or(0, |at| at + 1);
            (at, down)
        });
        items.push(DialogItem::list(&names, chosen).width(14));
        items.push(
            DialogItem::list(&DIRECTIONS, usize::from(descending))
                .width(8)
                .same_row(),
        );
    }
    items.push(DialogItem::separator());
    items.push(
        DialogItem::button(msg!(ButSave, "Save").text())
            .center_group()
            .default_button(),
    );
    items.push(
        DialogItem::button(msg!(ExpEmpty, "Save empty database").text())
            .center_group()
            .same_row(),
    );
    items
}

/// The export's choices as the dialog left them.
fn read_export(
    closed: &nc_plugin_sdk::Closed,
    kept: &Export,
    fields: &[(usize, String)],
) -> Export {
    let value = |at: usize| closed.values.get(at).cloned().unwrap_or_default();
    let index = |at: usize| usize::try_from(value(at).state).unwrap_or(0);
    let mut sort = Vec::new();
    for key in 0..3 {
        let at = 16 + key * 2;
        match index(at)
            .checked_sub(1)
            .and_then(|chosen| fields.get(chosen))
        {
            Some(&(field, _)) => sort.push((field, index(at + 1) == 1)),
            None => break,
        }
    }
    let format = |at: usize, kept: &DateFormat| {
        let text = value(at).text;
        if text.trim().is_empty() {
            kept.clone()
        } else {
            DateFormat::parse(text.trim())
        }
    };
    Export {
        file: value(1).text.trim().to_string(),
        form: Form::ALL[index(2).min(2)],
        coding: index(3).min(2),
        heads: value(5).checked(),
        actual: value(6).checked(),
        spaces: value(7).checked(),
        separator: value(8).checked(),
        sep: value(9).text,
        file_type: value(10).checked(),
        kind: value(11).text,
        formats: crate::value::Formats {
            date: format(13, &kept.formats.date),
            time: format(15, &kept.formats.time),
        },
        sort,
        empty: false,
    }
}

/// The page the export's texts go out in.
fn page_of(look: &Look, coding: usize) -> CodePage {
    match coding {
        1 => CodePage::Oem,
        2 => CodePage::Ansi,
        _ => look.coding.page(),
    }
}

/// F9: the export's dialog, then the file written and how many records went into it in how long.
pub fn export(host: &Host, look: &mut Look) -> Reply {
    let fields = sort_fields(look);
    let items = export_items(&look.export, &fields);
    let buttons = items.len() - 2;
    let dialog = Dialog::new(msg!(ExTitle, "Export").text(), items).help("Export");
    let closed = host.dialog(&dialog);
    let Some(button) = closed.button.and_then(|b| b.checked_sub(buttons)) else {
        return Reply::default();
    };
    let mut chosen = read_export(&closed, &look.export, &fields);
    if chosen.file.is_empty() {
        return Reply::default();
    }
    chosen.empty = button == 1;
    look.export = Export {
        empty: false,
        ..chosen.clone()
    };
    let path = beside(look, &chosen.path());
    if same_file(&path, Path::new(&look.name)) {
        error(
            host,
            msg!(BadExport, "Cannot export to current file!").text(),
        );
        return Reply::default();
    }
    let started = Instant::now();
    match write_whole(&path, |part| write_export(host, look, &chosen, part)) {
        Ok(count) => {
            let millis = started.elapsed().as_millis();
            let done = msg!(ExGood, "%ld records exported in %ld msec.")
                .text()
                .replacen("%ld", &count.to_string(), 1)
                .replacen("%ld", &millis.to_string(), 1);
            let path = path.to_string_lossy();
            let told = Message::new(msg!(ExTitle, "Export").text(), &[&path, "", &done]);
            let _ = host.show(&told.button_set(ButtonSet::Ok));
        }
        Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
        Err(_) => crate::forms::problem(host, crate::keys::Problem::Write),
    }
    Reply::draw()
}

/// Whether `path` is the table's file `table`: the same text whatever its case, or the same file once
/// both are resolved (`.\t.dbf`, `/` for `\`, a short name, a junction: review C2).
pub fn same_file(path: &Path, table: &Path) -> bool {
    if path.to_string_lossy().to_lowercase() == table.to_string_lossy().to_lowercase() {
        return true;
    }
    match (std::fs::canonicalize(path), std::fs::canonicalize(table)) {
        (Ok(path), Ok(table)) => path == table,
        _ => false,
    }
}

/// A file written by `write` under a name of its own beside `path` (`<path>.part`), put in its place
/// only when written whole: a failure or a cancel leaves `path` as it was.
pub fn write_whole<T>(
    path: &Path,
    write: impl FnOnce(&Path) -> std::io::Result<T>,
) -> std::io::Result<T> {
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let written = write(&part).and_then(|done| std::fs::rename(&part, path).map(|()| done));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

/// The file of the chosen form: how many records it holds.
fn write_export(
    host: &Host,
    look: &mut Look,
    export: &Export,
    path: &Path,
) -> std::io::Result<u32> {
    let tick = |done: u64, total: u64| {
        host.progress(done, total, "");
        host.cancelled()
    };
    let records = look.export_records(export, &tick)?;
    let page = page_of(look, export.coding);
    let encode = |text: &str| {
        host.encode(page, text)
            .unwrap_or_else(|| text.bytes().collect())
    };
    if export.form == Form::Dbf {
        return look.write_dbf(path, export, &records, &encode);
    }
    let mut out = BufWriter::new(File::create(path)?);
    if export.form == Form::Text {
        let windows = page == CodePage::Ansi;
        let sep = export::separator(export, windows, &encode);
        look.write_text(&mut out, export, &records, &sep, &encode)?;
    } else {
        look.write_html(&mut out, export, &records, &encode)?;
    }
    out.flush()?;
    Ok(if export.empty {
        0
    } else {
        u32::try_from(records.len()).unwrap_or(u32::MAX)
    })
}

/// Shift+F9: a table's name, its matching fields' records appended.
pub fn import(host: &Host, look: &mut Look) -> Reply {
    if look.options.look_only {
        crate::forms::problem(host, crate::keys::Problem::LookOnly);
        return Reply::default();
    }
    let title = msg!(ImpTitle, "Import").text();
    let Some(name) = host.input(
        title,
        msg!(ImpFileName, "Enter filename for import").text(),
        "",
    ) else {
        return Reply::default();
    };
    let path = beside(look, name.trim());
    if let Err(err) = look.import(&path) {
        let text = if err.kind() == std::io::ErrorKind::PermissionDenied {
            msg!(BadWrite, "Cannot write file!").text()
        } else {
            msg!(NoOpen, "Cannot open file!").text()
        };
        error(host, text);
    }
    Reply::draw()
}

#[cfg(test)]
#[path = "exporting_tests.rs"]
mod tests;
