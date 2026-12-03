//! The texts of LookDBF's small windows: F2's structure (`ShowFields`), F6's sums (`ShowSum`), Alt+F8's
//! record number (`GoAsk`), Shift+Ins's hidden columns (`ClmnInsert`), the memo's title (`ShowMemo`).

use nc_plugin_sdk::msg;

use crate::look::Look;
use crate::value::{self, Sum};

/// The table's kind as F2 names it.
pub fn kind_name(kind: u8) -> &'static str {
    match kind {
        0x03 | 0x83 => "dBase III+",
        0x8b => "dBase IV",
        0xf5 | 0xfb | 0x30 | 0x43 => "FoxPro",
        0x31 | 0x32 => "FoxPro(ai)",
        _ => "<Unknown>",
    }
}

/// F2's lines above the fields: kind, last update, index, header and record lengths, fields.
pub fn info_lines(look: &Look) -> Vec<String> {
    let header = &look.table.header;
    let [year, month, day] = header.updated;
    let yes_no = if header.raw[28] != 0 {
        msg!(Yes, "Yes").text()
    } else {
        msg!(No, "No").text()
    };
    vec![
        format!(
            "{:<16} {:>10}  {:02X}h",
            msg!(FileType, "File type").text(),
            kind_name(header.kind),
            header.kind
        ),
        format!(
            "{:<22}{day:>2}/{month:02}/{:04}",
            msg!(LastUpdate, "Last update").text(),
            u32::from(year) + 1900
        ),
        format!("{:<24}   {yes_no:>5}", msg!(IndexFile, "Index file").text()),
        format!(
            "{:<24}   {:>5}",
            msg!(HeadLen, "Header length").text(),
            header.start
        ),
        format!(
            "{:<24}   {:>5}",
            msg!(RecLen, "Record length").text(),
            header.record_len
        ),
        format!(
            "{:<24}   {:>5}",
            msg!(NumField, "Fields number").text(),
            look.fields.len()
        ),
    ]
}

/// F2's fields: name and kind (`NAME        N  8.2  Number`).
pub fn field_lines(look: &Look) -> Vec<String> {
    (look.fields.iter())
        .map(|&at| {
            let field = &look.table.fields[at];
            format!(
                "{:<10}  {}",
                look.text(&field.name),
                value::kind_line(field)
            )
        })
        .collect()
}

/// Why F6 has no sums.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoSum {
    NoMarks,
    NoNumbers,
}

/// F6's lines: each shown numeric column's name and its sum over the marked records.
pub fn sum_lines(look: &mut Look) -> Result<Vec<String>, NoSum> {
    if look.records.marked() == 0 {
        return Err(NoSum::NoMarks);
    }
    let numeric: Vec<(String, usize)> = (0..look.columns.shown.len())
        .filter(|&column| look.field_of(column).is_some_and(|f| f.is_numeric()))
        .map(|column| {
            let name = look.text(&look.columns.shown[column].name);
            (name, look.fields[look.columns.shown[column].field])
        })
        .collect();
    if numeric.is_empty() {
        return Err(NoSum::NoNumbers);
    }
    let mut sums: Vec<Sum> = (numeric.iter())
        .map(|&(_, at)| value::zero(&look.table.fields[at]))
        .collect();
    for number in 1..=look.table.count {
        if !look.records.is_marked(number) {
            continue;
        }
        let Some(record) = look.record(number) else {
            break;
        };
        for (sum, &(_, at)) in sums.iter_mut().zip(&numeric) {
            *sum = value::add(*sum, &look.table.fields[at], &record);
        }
    }
    let width = numeric.iter().map(|(name, _)| name.chars().count()).max();
    let width = width.unwrap_or(0);
    let lines = (numeric.iter().zip(sums))
        .map(|((name, at), sum)| {
            let text = value::sum_text(sum, &look.table.fields[*at]);
            format!("{name:<width$}{text}")
        })
        .collect();
    Ok(lines)
}

/// Alt+F8's answer as a record: `N` itself, `+N` / `-N` from the current one (kept within the table);
/// none for anything else or a number past the table.
pub fn go_to_target(text: &str, current: u32, count: u32) -> Option<u32> {
    let text = text.trim();
    let relative = |digits: &str| digits.trim().parse::<u64>().ok();
    if let Some(down) = text.strip_prefix('+') {
        let target = u64::from(current).saturating_add(relative(down)?);
        return Some(target.min(u64::from(count)) as u32);
    }
    if let Some(up) = text.strip_prefix('-') {
        let target = u64::from(current).saturating_sub(relative(up)?).max(1);
        return Some(target as u32);
    }
    let number: u32 = text.parse().ok()?;
    (1..=count).contains(&number).then_some(number)
}

/// Shift+Ins's menu: the hidden columns' names, the most recent first; a choice's place in
/// `columns.hidden` is `len - 1 - item`.
pub fn hidden_names(look: &Look) -> Vec<String> {
    (look.columns.hidden.iter().rev())
        .map(|column| look.text(&column.name))
        .collect()
}

/// A memo's title in the viewer: the column's name, the record's number, the memo's block.
pub fn memo_title(name: &str, record: u32, block: u64) -> String {
    format!("{name}─{record}─{block}")
}

#[cfg(test)]
#[path = "info_tests.rs"]
mod tests;
