//! LookDBF's editing dialogs through the program's: F4's record (`EditRecord`, `EditDialog`: the
//! shown fields, a page at a time, Save, Append, the pages' arrows), Shift+F2's header (`EditHeader`),
//! Ctrl+F2's pack (`PackDbf`), Enter's value encoded (`EditField`).

use nc_plugin_sdk::{ButtonSet, Dialog, DialogItem, Host, Message, Reply, msg};

use crate::keys::Problem;
use crate::look::Look;
use crate::{set, value};

/// A problem told as LookDBF tells it.
pub fn problem(host: &Host, problem: Problem) {
    let text = match problem {
        Problem::LookOnly => msg!(LookOnly, "File change is forbidden!").text(),
        Problem::NoMarks => msg!(NoSelect, "No selected records!").text(),
        Problem::Read | Problem::Write => msg!(BadWrite, "Cannot write file!").text(),
    };
    crate::window::error(host, text);
}

/// `text` (the line's characters) as the table's bytes: a text field's in the coding shown.
fn encoded(host: &Host, look: &Look, column: usize, text: &str) -> Vec<u8> {
    let char_field = look.field_of(column).is_some_and(|field| field.is_char());
    if char_field {
        host.encode(look.coding.page(), text)
            .unwrap_or_else(|| text.bytes().collect())
    } else {
        text.bytes().collect()
    }
}

/// Enter's line accepted: its value written.
pub fn store(host: &Host, look: &mut Look) -> crate::keys::Act {
    let Some(edit) = &look.edit else {
        return crate::keys::Act::Nothing;
    };
    let bytes = encoded(host, look, edit.column, &edit.line.value());
    look.store(&bytes)
}

/// A mask in FAR's digits (`99/99/9999`) of a format's sample.
fn mask_of(format: &crate::dates::DateFormat) -> String {
    (crate::edit::sample(format).chars())
        .map(|ch| if ch.is_ascii_digit() { '9' } else { ch })
        .collect()
}

/// One field's line of F4's dialog: its label, its value, its width, its mask.
struct Line {
    column: usize,
    label: String,
    value: String,
    width: usize,
    mask: Option<String>,
}

fn record_lines(look: &mut Look, record: &[u8]) -> Vec<Line> {
    (0..look.columns.shown.len())
        .filter_map(|column| {
            let field = look.field_of(column)?.clone();
            let value = look.input_text(&field, record);
            let mask = match field.kind {
                b'D' => Some(mask_of(&look.input.date)),
                b'T' => Some(mask_of(&look.input.time)),
                _ => None,
            };
            Some(Line {
                column,
                label: look.text(&look.columns.shown[column].name),
                value,
                width: value::width(&field, &look.input),
                mask,
            })
        })
        .collect()
}

/// How a page of F4's dialog ended.
enum Page {
    Save,
    Append,
    Previous,
    Next,
    Cancel,
}

fn show_page(host: &Host, lines: &mut [Line], first: bool, last: bool, room: usize) -> Page {
    let label_width = lines
        .iter()
        .map(|l| l.label.chars().count())
        .max()
        .unwrap_or(0);
    let mut items = Vec::new();
    for line in lines.iter() {
        let label = format!("{:>label_width$}", line.label);
        items.push(DialogItem::text(&label));
        let width = line.width.min(room.saturating_sub(label_width).max(4)) as u32;
        let edit = match &line.mask {
            Some(mask) => DialogItem::fixed(mask, &line.value),
            None => DialogItem::edit(&line.value),
        };
        items.push(edit.same_row().width(width));
    }
    let fields = items.len();
    items.push(DialogItem::separator());
    let mut buttons = Vec::new();
    if !first {
        buttons.push((Page::Previous, "◄─".to_string()));
    }
    buttons.push((Page::Save, msg!(ButSave, "Save").text().to_string()));
    buttons.push((Page::Append, msg!(ButAdd, "Append").text().to_string()));
    if !last {
        buttons.push((Page::Next, "─►".to_string()));
    }
    for (at, (_, label)) in buttons.iter().enumerate() {
        let button = DialogItem::button(label).center_group();
        let button = if at == 0 { button } else { button.same_row() };
        let is_save = label == msg!(ButSave, "Save").text();
        items.push(if is_save {
            button.default_button()
        } else {
            button
        });
    }
    let title = msg!(EditTitle, "Edit").text();
    let closed = host.dialog(&Dialog::new(title, items).help("Edit"));
    for (at, line) in lines.iter_mut().enumerate() {
        if let Some(value) = closed.values.get(at * 2 + 1) {
            line.value = value.text.clone();
        }
    }
    let Some(button) = closed.button.and_then(|b| b.checked_sub(fields + 1)) else {
        return Page::Cancel;
    };
    buttons
        .into_iter()
        .nth(button)
        .map_or(Page::Cancel, |(page, _)| page)
}

/// F4: the current record's shown fields in pages of what fits; Save writes them back, Append adds a
/// record of them (the hidden fields empty), as LookDBF's.
pub fn record(host: &Host, look: &mut Look) -> Reply {
    let Some(number) = look.current_record() else {
        return Reply::default();
    };
    let Some(record) = look.record(number) else {
        problem(host, Problem::Read);
        return Reply::default();
    };
    let mut lines = record_lines(look, &record);
    let per_page = look.height.saturating_sub(6).max(1);
    let pages = lines.len().div_ceil(per_page).max(1);
    let room = look.width.saturating_sub(13);
    let mut page = 0;
    let append = loop {
        let start = page * per_page;
        let end = (start + per_page).min(lines.len());
        match show_page(
            host,
            &mut lines[start..end],
            page == 0,
            page + 1 == pages,
            room,
        ) {
            Page::Save => break false,
            Page::Append => break true,
            Page::Previous => page = page.saturating_sub(1),
            Page::Next => page = (page + 1).min(pages - 1),
            Page::Cancel => return Reply::default(),
        }
    };
    if look.options.look_only {
        problem(host, Problem::LookOnly);
        return Reply::default();
    }
    let mut written = if append {
        look.table.blank_record()
    } else {
        record
    };
    let flags = look.table.null_flags;
    for line in &lines {
        let bytes = encoded(host, look, line.column, &line.value);
        if let Some(field) = look.field_of(line.column) {
            set::set_field(field, &mut written, flags, &look.input, &bytes);
        }
    }
    let done = if append {
        look.table.append(&written).map(|number| {
            look.records.grow(number);
        })
    } else {
        look.table.write_record(number, &written)
    };
    if done.is_err() {
        problem(host, Problem::Write);
    }
    Reply::draw()
}

/// Shift+F2: the header's kind, last update and index flag (LookDBF's `EditHeader`).
pub fn header(host: &Host, look: &mut Look) -> Reply {
    let header = &look.table.header;
    let [year, month, day] = header.updated;
    let date = format!("{day:02}/{month:02}/{:04}", u32::from(year) + 1900);
    let labels = [
        msg!(FileType, "File type").text(),
        msg!(LastUpdate, "Last update").text(),
        msg!(IndexFile, "Index file").text(),
    ];
    let wide = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let label = |at: usize| DialogItem::text(&format!("{:<wide$}", labels[at]));
    let items = vec![
        label(0),
        DialogItem::fixed("HH", &format!("{:02X}", header.kind))
            .same_row()
            .focus(),
        label(1),
        DialogItem::fixed("99/99/9999", &date).same_row(),
        label(2),
        DialogItem::fixed("HH", &format!("{:02X}", header.raw[28])).same_row(),
        DialogItem::separator(),
        DialogItem::button(msg!(ButSave, "Save").text())
            .center_group()
            .default_button(),
        DialogItem::button(msg!(ButCancel, "Cancel").text())
            .center_group()
            .same_row(),
    ];
    let dialog = Dialog::new(msg!(EditTitle, "Edit").text(), items).help("Functions");
    let closed = host.dialog(&dialog);
    if closed.button != Some(7) {
        return Reply::default();
    }
    let text = |at: usize| closed.values.get(at).map_or("", |v| v.text.trim());
    let header = &mut look.table.header;
    if let Ok(kind) = u8::from_str_radix(text(1), 16) {
        header.kind = kind;
    }
    if let Ok(index) = u8::from_str_radix(text(5), 16) {
        header.raw[28] = index;
    }
    if let Some(updated) = read_update(text(3)) {
        header.updated = updated;
    }
    if look.table.save_header().is_err() {
        problem(host, Problem::Write);
    }
    Reply::draw()
}

/// `dd/mm/yyyy` as the header keeps it (years since 1900, month, day); none for a year before 1900 or a
/// day or month past 255.
pub fn read_update(text: &str) -> Option<[u8; 3]> {
    let mut parts = text.split('/').map(|part| part.trim().parse::<u32>().ok());
    let (day, month, year) = (parts.next()??, parts.next()??, parts.next()??);
    let year = u8::try_from(year.checked_sub(1900)?).ok()?;
    Some([year, u8::try_from(month).ok()?, u8::try_from(day).ok()?])
}

/// Ctrl+F2: asked, the deleted records packed out, told (LookDBF's `PackDbf`).
pub fn pack(host: &Host, look: &mut Look) -> Reply {
    let title = msg!(PkTitle, "Packing").text();
    let asked = Message::new("", &[title]).button_set(ButtonSet::OkCancel);
    if host.show(&asked) != Some(0) {
        return Reply::default();
    }
    match look.table.pack() {
        Ok(count) => {
            look.records = crate::records::Records::new(count, look.page());
            let done = msg!(PkGood, "Successfuly finished!").text();
            let told = Message::new(title, &[done]).button_set(ButtonSet::Ok);
            let _ = host.show(&told);
            if count == 0 {
                return Reply::close();
            }
        }
        Err(_) => problem(host, Problem::Write),
    }
    Reply::draw()
}

#[cfg(test)]
#[path = "forms_tests.rs"]
mod tests;
