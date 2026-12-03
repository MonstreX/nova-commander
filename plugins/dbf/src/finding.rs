//! LookDBF's search dialogs through the program's: F7 / Ctrl+F's sample (`FindAskSample`), Alt+F7's
//! conditions (`CondAsk`), Ctrl+F7's replace (`ReplaceDlg`, `ReplaceAsk`), and what they found
//! (`ShowFindMsg`, `ShowReplMsg`).

use nc_plugin_sdk::{ButtonSet, Closed, CodePage, Dialog, DialogItem, Host, Message, Reply, msg};

use crate::find::{Condition, Conditions, OPERATORS, RELATIONS, Sample};
use crate::forms::problem;
use crate::look::Look;
use crate::search::{Scope, Spot};
use crate::table::Field;

/// What the found told: the search and how many were found (none: "NOT found").
fn told(host: &Host, look: &Look, found: Option<u32>) {
    let what = if look.find.conditions.is_some() {
        look.search_label()
    } else {
        format!("<<{}>>", look.find.sample.text)
    };
    let count = match found {
        Some(count) if count > 0 => format!("{} {count}.", msg!(FindYes, "Found").text()),
        _ => format!("{}.", msg!(FindNo, "NOT found").text()),
    };
    let title = msg!(FindTitle, "Search").text();
    let _ = host.show(&Message::new(title, &[&what, &count]).button_set(ButtonSet::Ok));
}

/// Shift+F7, F3: the next find, or "NOT found".
pub fn next(host: &Host, look: &mut Look) -> Reply {
    if !look.has_search() {
        return Reply::default();
    }
    if !look.find_next() {
        told(host, look, None);
    }
    Reply::draw()
}

/// A dialog's "Find first" / "Select found recs" / "Unselect found recs" done.
fn act(host: &Host, look: &mut Look, button: usize) -> Reply {
    match button {
        0 => next(host, look),
        _ => {
            let count = look.mark_found(button == 1);
            told(host, look, Some(count));
            Reply::draw()
        }
    }
}

/// The three buttons ending a search dialog; the marking ones off where there is nothing to do.
fn search_buttons(look: &Look) -> Vec<DialogItem> {
    let all_marked = look.records.marked() >= look.table.count;
    vec![
        DialogItem::button(msg!(FindFirst, "Find first").text())
            .center_group()
            .default_button(),
        DialogItem::button(msg!(FindMark, "S&elect found recs").text())
            .center_group()
            .same_row()
            .disabled(all_marked),
        DialogItem::button(msg!(FindUnmark, "Unselect found recs").text())
            .center_group()
            .same_row()
            .disabled(look.records.marked() == 0),
    ]
}

/// The masks typed in a dialog (both characters, else the ones kept).
fn masks_of(text: &str, kept: [char; 2]) -> [char; 2] {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(single), Some(multi)) if single != ' ' && multi != ' ' => [single, multi],
        _ => kept,
    }
}

fn masks_item(sample: &Sample) -> [DialogItem; 2] {
    let masks: String = sample.masks.iter().collect();
    [
        DialogItem::fixed("XX", &masks),
        DialogItem::text(msg!(ReplMask, "Masking characters").text()).same_row(),
    ]
}

/// F7 / Ctrl+F: the sample, inverted, in all fields, case sensitive, whole words, the masks.
pub fn sample(host: &Host, look: &mut Look) -> Reply {
    let sample = look.find.sample.clone();
    let mut items = vec![
        DialogItem::edit(&sample.text).history("SearchText", false),
        DialogItem::check(
            msg!(
                FindInvert,
                "Inversion. Find fields that doesn't contain sample"
            )
            .text(),
            sample.invert,
        ),
        DialogItem::check(msg!(FindAll, "Search in all fields").text(), sample.all),
        DialogItem::check(msg!(FindCase, "Case Sensitive").text(), sample.case),
        DialogItem::check(msg!(ReplWords, "Whole words only").text(), sample.words),
    ];
    items.extend(masks_item(&sample));
    items.push(DialogItem::separator());
    let first = items.len();
    items.extend(search_buttons(look));
    let dialog = Dialog::new(msg!(FindTitle, "Search").text(), items).help("Search");
    let closed = host.dialog(&dialog);
    let Some(button) = closed.button.and_then(|b| b.checked_sub(first)) else {
        return Reply::default();
    };
    let value = |at: usize| closed.values.get(at).cloned().unwrap_or_default();
    look.find.sample = Sample {
        text: value(0).text,
        invert: value(1).checked(),
        all: value(2).checked(),
        case: value(3).checked(),
        words: value(4).checked(),
        masks: masks_of(&value(5).text, sample.masks),
    };
    look.find.conditions = None;
    if look.find.sample.text.is_empty() {
        return Reply::draw();
    }
    act(host, look, button)
}

/// The fields a condition may name: the shown ones but memos, pictures and the system field.
fn condition_fields(look: &Look) -> Vec<(usize, String)> {
    (0..look.columns.shown.len())
        .filter_map(|column| {
            let field = look.field_of(column)?;
            let index = look.fields.get(look.columns.shown[column].field).copied()?;
            (!matches!(field.kind, b'M' | b'G' | b'P' | b'0'))
                .then(|| (index, look.text(&look.columns.shown[column].name)))
        })
        .collect()
}

fn condition_items(fields: &[(usize, String)], condition: &Condition) -> [DialogItem; 3] {
    let names: Vec<&str> = fields.iter().map(|(_, name)| name.as_str()).collect();
    let chosen = (fields.iter())
        .position(|(field, _)| *field == condition.field)
        .unwrap_or(0);
    [
        DialogItem::list(&names, chosen).width(14),
        DialogItem::list(&RELATIONS, condition.relation)
            .width(4)
            .same_row(),
        DialogItem::edit(&condition.text)
            .history("LookDBFCond", false)
            .same_row()
            .width(24),
    ]
}

fn read_condition(closed: &Closed, at: usize, fields: &[(usize, String)]) -> Condition {
    let value = |at: usize| closed.values.get(at).cloned().unwrap_or_default();
    let chosen = usize::try_from(value(at).state).unwrap_or(0);
    Condition {
        field: fields.get(chosen).map_or(0, |(field, _)| *field),
        relation: usize::try_from(value(at + 1).state)
            .unwrap_or(0)
            .min(RELATIONS.len() - 1),
        text: value(at + 2).text.trim_end().to_string(),
    }
}

/// Alt+F7: two conditions joined by an operator; the search they make stays until F7's next.
pub fn conditions(host: &Host, look: &mut Look) -> Reply {
    let fields = condition_fields(look);
    if fields.is_empty() {
        return Reply::default();
    }
    let kept = look.find.conditions.clone().unwrap_or_default();
    let mut items = Vec::new();
    items.extend(condition_items(&fields, &kept.first));
    items.push(DialogItem::list(&OPERATORS, kept.operator).width(6));
    items.extend(condition_items(&fields, &kept.second));
    items.push(DialogItem::separator());
    let first = items.len();
    items.extend(search_buttons(look));
    let dialog = Dialog::new(msg!(FindTitle, "Search").text(), items).help("Cond");
    let closed = host.dialog(&dialog);
    let Some(button) = closed.button.and_then(|b| b.checked_sub(first)) else {
        return Reply::default();
    };
    let operator = closed
        .values
        .get(3)
        .map_or(0, |v| usize::try_from(v.state).unwrap_or(0));
    look.find.conditions = Some(Conditions {
        first: read_condition(&closed, 0, &fields),
        operator: operator.min(OPERATORS.len() - 1),
        second: read_condition(&closed, 4, &fields),
    });
    act(host, look, button)
}

/// `text` as the table's bytes for `field` (a text field's in the coding shown).
fn encode(host: &Host, page: CodePage, field: &Field, text: &str) -> Vec<u8> {
    if field.is_char() {
        host.encode(page, text)
            .unwrap_or_else(|| text.bytes().collect())
    } else {
        text.bytes().collect()
    }
}

/// A date's or a stamp's length changed by a replace: LookDBF refuses it.
fn bad_lengths(look: &Look, with: &str) -> bool {
    if look.find.sample.text.chars().count() == with.chars().count() {
        return false;
    }
    let columns: Vec<usize> = if look.find.sample.all {
        (0..look.columns.shown.len()).collect()
    } else {
        vec![look.columns.current]
    };
    (columns.into_iter())
        .filter_map(|column| look.field_of(column))
        .any(|field| matches!(field.kind, b'D' | b'T'))
}

/// Ctrl+F7: the sample, its replacement, in all fields, case sensitive, whole words, prompting, the
/// masks; replaced in the marked, the unmarked or all records.
pub fn replace(host: &Host, look: &mut Look) -> Reply {
    let sample = look.find.sample.clone();
    let mut items = vec![
        DialogItem::text(msg!(ReplFind, "Search").text()),
        DialogItem::edit(&sample.text).history("SearchText", false),
        DialogItem::text(msg!(ReplRepl, "Replace by").text()),
        DialogItem::edit("").history("ReplaceText", false).focus(),
        DialogItem::check(msg!(FindAll, "Search in all fields").text(), sample.all),
        DialogItem::check(msg!(FindCase, "Case Sensitive").text(), sample.case),
        DialogItem::check(msg!(ReplWords, "Whole words only").text(), sample.words),
        DialogItem::check(
            msg!(ReplConf, "Prompt on replace").text(),
            look.find.confirm,
        ),
    ];
    items.extend(masks_item(&sample));
    items.push(DialogItem::separator());
    let first = items.len();
    let marked = look.records.marked();
    items.extend([
        DialogItem::button(msg!(ReplMark, "In marked only").text())
            .center_group()
            .disabled(marked == 0),
        DialogItem::button(msg!(ReplUn, "In unmarked only").text())
            .center_group()
            .same_row()
            .disabled(marked >= look.table.count || look.records.marked_only()),
        DialogItem::button(msg!(ReplAll, "In whole file").text())
            .center_group()
            .same_row()
            .default_button(),
    ]);
    let dialog = Dialog::new(msg!(ReplTitle, "Replace").text(), items).help("Search");
    let closed = host.dialog(&dialog);
    let Some(button) = closed.button.and_then(|b| b.checked_sub(first)) else {
        return Reply::default();
    };
    let value = |at: usize| closed.values.get(at).cloned().unwrap_or_default();
    look.find.sample = Sample {
        text: value(1).text,
        invert: false,
        all: value(4).checked(),
        case: value(5).checked(),
        words: value(6).checked(),
        masks: masks_of(&value(8).text, sample.masks),
    };
    look.find.confirm = value(7).checked();
    look.find.conditions = None;
    let with = value(3).text;
    if look.find.sample.text.is_empty() {
        return Reply::draw();
    }
    if bad_lengths(look, &with) {
        crate::window::error(
            host,
            msg!(BadRepl, "Bad replace for field types D and T.").text(),
        );
        return Reply::draw();
    }
    let scope = [Scope::Marked, Scope::Unmarked, Scope::All][button.min(2)];
    let count = replace_in(host, look, scope, &with);
    let made = format!("{count} {}", msg!(ReplYes, "replaces made.").text());
    let told = Message::new(msg!(ReplTitle, "Replace").text(), &[&made]);
    let _ = host.show(&told.button_set(ButtonSet::Ok));
    Reply::draw()
}

/// The replaces from the first record on, each asked when prompting: how many were made.
fn replace_in(host: &Host, look: &mut Look, scope: Scope, with: &str) -> u32 {
    let column = if look.find.sample.all {
        0
    } else {
        look.columns.current
    };
    let mut spot = Spot {
        record: 1,
        column,
        place: 0,
    };
    let page = look.coding.page();
    let coded = |field: &Field, text: &str| encode(host, page, field, text);
    let mut count = 0;
    loop {
        if !look.find.confirm {
            return count + finish(host, look.replace_all(spot, scope, with, &coded));
        }
        let Some((found, len)) = look.match_from(spot, scope) else {
            return count;
        };
        look.go_found(found);
        let preview = look
            .replaced(found, len, with)
            .map(|(text, _)| text)
            .unwrap_or_default();
        let name = look
            .columns
            .shown
            .get(found.column)
            .map(|c| look.text(&c.name))
            .unwrap_or_default();
        let place = format!("{name}, {}", found.record);
        let buttons = [
            msg!(Yes, "Yes").text(),
            msg!(No, "No").text(),
            msg!(All, "All").text(),
        ];
        let asked = Message::new(
            msg!(ReplAsk, "Replace?").text(),
            &[&place, preview.trim_end()],
        )
        .buttons(&buttons);
        match host.show(&asked) {
            Some(0) => match look.replace_at(found, len, with, &coded) {
                Ok(next) => {
                    count += 1;
                    spot = Spot {
                        place: next,
                        ..found
                    };
                }
                Err(err) => {
                    problem(host, err);
                    return count;
                }
            },
            Some(1) => {
                spot = Spot {
                    place: found.place + len.max(1),
                    ..found
                }
            }
            Some(2) => return count + finish(host, look.replace_all(found, scope, with, &coded)),
            _ => return count,
        }
    }
}

/// Replaces counted, a problem told.
fn finish(host: &Host, done: Result<u32, crate::keys::Problem>) -> u32 {
    done.unwrap_or_else(|err| {
        problem(host, err);
        0
    })
}
