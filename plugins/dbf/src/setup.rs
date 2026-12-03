//! LookDBF's configuration dialog (`Configure`: Options > Plugins configuration and Alt+F1 in a table)
//! and Shift+F8's second code page (`TableSelect`) through the program's dialog and menu. The colours
//! are the theme's (ADR-0008) and a memo is always shown full screen (U6c), so neither is asked.

use nc_plugin_sdk::{CodePage, Dialog, DialogItem, Host, Menu, MenuItem, msg};

use crate::config::{self, Config};
use crate::dates::DateFormat;
use crate::value::Formats;

/// The single-byte code pages offered as the second one, with their names.
const PAGES: [(u32, &str); 27] = [
    (437, "OEM United States"),
    (737, "OEM Greek"),
    (775, "OEM Baltic"),
    (850, "OEM Multilingual Latin 1"),
    (852, "OEM Latin 2"),
    (855, "OEM Cyrillic"),
    (857, "OEM Turkish"),
    (862, "OEM Hebrew"),
    (866, "OEM Russian"),
    (874, "Thai (Windows)"),
    (1250, "Central European (Windows)"),
    (1251, "Cyrillic (Windows)"),
    (1252, "Western European (Windows)"),
    (1253, "Greek (Windows)"),
    (1254, "Turkish (Windows)"),
    (1255, "Hebrew (Windows)"),
    (1256, "Arabic (Windows)"),
    (1257, "Baltic (Windows)"),
    (1258, "Vietnamese (Windows)"),
    (10000, "Western European (Mac)"),
    (10007, "Cyrillic (Mac)"),
    (20866, "Cyrillic (KOI8-R)"),
    (21866, "Cyrillic (KOI8-U)"),
    (28591, "Western European (ISO)"),
    (28592, "Central European (ISO)"),
    (28595, "Cyrillic (ISO)"),
    (28597, "Greek (ISO)"),
];

/// The code pages the program converts (0 first: the system's Windows page), as the list shows them.
pub fn code_pages(host: &Host) -> Vec<(u32, String)> {
    let mut pages = vec![(0, "Current Windows Code Table".to_string())];
    pages.extend(
        (PAGES.iter())
            .filter(|(page, _)| host.decode(CodePage::Number(*page), b"A").is_some())
            .map(|(page, name)| (*page, format!("{page:>5}  {name}"))),
    );
    pages
}

/// `text` padded to `width` characters.
fn pad(text: &str, width: usize) -> String {
    format!("{text:<width$}")
}

/// The width of a date's and a date-time's edit.
const DATE_WIDTH: u32 = 11;
const TIME_WIDTH: u32 = 24;

/// A row of a label and the date's and the date-time's formats.
fn format_row(label: &str, width: usize, formats: &Formats) -> [DialogItem; 3] {
    [
        DialogItem::text(&pad(label, width)),
        DialogItem::edit(&formats.date.source())
            .width(DATE_WIDTH)
            .same_row(),
        DialogItem::edit(&formats.time.source())
            .width(TIME_WIDTH)
            .same_row(),
    ]
}

/// The items' places the answers are read from.
const CODING: usize = 0;
const NUMBERS: usize = 2;
const SEPARATOR: usize = 3;
const AUTOSAVE: usize = 5;
const MASKS: usize = 6;
const VIEW: usize = 11;
const EDIT: usize = 15;
const EXPORT: usize = 19;
const TABLE: usize = 23;
const MEMO: usize = 25;

fn config_items(config: &Config, pages: &[(u32, String)]) -> Vec<DialogItem> {
    let labels = [
        msg!(CfgShow, "View").text(),
        msg!(CfgEdit, "Edit").text(),
        msg!(ExTitle, "Export").text(),
        msg!(CfgTable, "Table").text(),
        msg!(CfgMemExt, "Memo:").text(),
        msg!(ExFormat, "Format").text(),
    ];
    let width = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0) + 1;
    let windows = if config.table == 0 { "Win" } else { "Alt" };
    let page = pages
        .iter()
        .position(|(p, _)| *p == config.table)
        .unwrap_or(0);
    let names: Vec<&str> = pages.iter().map(|(_, name)| name.as_str()).collect();
    let masks: String = config.masks.iter().collect();
    let head = format!(
        "{}{} T (DateTime)",
        pad(&format!("{}:", labels[5]), width + 1),
        pad("D (Date)", usize::try_from(DATE_WIDTH).unwrap_or_default())
    );
    let mut items = vec![
        DialogItem::list(&["DOS", windows], usize::from(config.win)).width(5),
        DialogItem::text(msg!(CfgCodeDef, "Default coding").text()).same_row(),
        DialogItem::check(
            msg!(CfgRecNum, "Show records numbers").text(),
            config.line_nums,
        ),
        DialogItem::fixed("XX", &config.separator),
        DialogItem::text(msg!(CfgSep, "Export separator").text()).same_row(),
        DialogItem::check(
            msg!(CfgAutoSave, "Autosave template").text(),
            config.autosave,
        ),
        DialogItem::fixed("XX", &masks),
        DialogItem::text(msg!(ReplMask, "Masking characters").text()).same_row(),
        DialogItem::text(&head),
        DialogItem::separator(),
    ];
    items.extend(format_row(labels[0], width, &config.view));
    items.push(DialogItem::separator());
    items.extend(format_row(labels[1], width, &config.input));
    items.push(DialogItem::separator());
    items.extend(format_row(labels[2], width, &config.export));
    items.push(DialogItem::separator());
    items.push(DialogItem::text(&pad(labels[3], width)));
    items.push(
        DialogItem::list(&names, page)
            .width(DATE_WIDTH + TIME_WIDTH + 1)
            .same_row(),
    );
    items.push(DialogItem::text(&pad(labels[4], width)));
    items.push(
        DialogItem::edit(&config.memo)
            .width(DATE_WIDTH + TIME_WIDTH + 1)
            .same_row(),
    );
    items.push(DialogItem::separator());
    items.push(
        DialogItem::button(msg!(ButSave, "Save").text())
            .center_group()
            .default_button(),
    );
    items.push(
        DialogItem::button(msg!(ButCancel, "Cancel").text())
            .center_group()
            .same_row(),
    );
    items
}

/// The configuration's dialog; the configuration saved, `None` when cancelled.
pub fn configure(host: &Host) -> Option<Config> {
    let kept = Config::load(&|key| host.setting(key));
    let pages = code_pages(host);
    let items = config_items(&kept, &pages);
    let save = items.len() - 2;
    let dialog = Dialog::new(msg!(Title, "DBF tables").text(), items).help("Config");
    let closed = host.dialog(&dialog);
    if closed.button != Some(save) {
        return None;
    }
    let value = |at: usize| closed.values.get(at).cloned().unwrap_or_default();
    let format = |at: usize, kept: &DateFormat| {
        let text = value(at).text;
        if text.trim().is_empty() {
            kept.clone()
        } else {
            DateFormat::parse(text.trim())
        }
    };
    let formats = |at: usize, kept: &Formats| Formats {
        date: format(at, &kept.date),
        time: format(at + 1, &kept.time),
    };
    let page = usize::try_from(value(TABLE).state).unwrap_or(0);
    let config = Config {
        win: value(CODING).state == 1,
        line_nums: value(NUMBERS).checked(),
        separator: config::separator_of(&value(SEPARATOR).text),
        autosave: value(AUTOSAVE).checked(),
        masks: config::masks_of(value(MASKS).text.trim()),
        view: formats(VIEW, &kept.view),
        input: formats(EDIT, &kept.input),
        export: formats(EXPORT, &kept.export),
        table: pages.get(page).map_or(0, |(page, _)| *page),
        memo: value(MEMO).text.to_uppercase(),
    };
    config.save(&mut |key, value| host.set_setting(key, value));
    Some(config)
}

/// Shift+F8: the second code page from the list (the current one chosen); `None` when cancelled.
pub fn table(host: &Host, current: Option<u32>) -> Option<u32> {
    let pages = code_pages(host);
    let chosen = pages
        .iter()
        .position(|(p, _)| Some(*p) == current)
        .unwrap_or(0);
    let items = pages.iter().map(|(_, name)| MenuItem::new(name)).collect();
    let menu = Menu::new(msg!(CfgTable, "Table").text(), items)
        .wrap()
        .selected(chosen)
        .help("Tables");
    let item = host.menu(&menu)?.item?;
    pages.get(item).map(|(page, _)| *page)
}
