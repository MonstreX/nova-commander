//! LookDBF's configuration kept in the plugin's settings.

use std::collections::HashMap;

use super::*;

#[test]
fn defaults_are_lookdbfs() {
    let config = Config::load(&|_| None);
    assert_eq!(config, Config::default());
    assert!(config.win && !config.line_nums && !config.autosave);
    assert_eq!(config.masks, ['?', '%']);
    assert_eq!(config.separator, "│");
    assert_eq!(config.view.date.source(), "dd/mm/yyyy");
    assert_eq!(config.input.time.source(), "dd/mm/yyyy-hh:mi:se");
    assert_eq!(config.memo, DEFAULT_PAIRS);
}

#[test]
fn saved_values_come_back() {
    let config = Config {
        win: false,
        line_nums: true,
        separator: "09".to_string(),
        autosave: true,
        masks: ['_', '*'],
        view: Formats {
            date: DateFormat::parse("yyyy-mm-dd"),
            time: DateFormat::parse("hh:mi"),
        },
        input: Formats {
            date: DateFormat::parse("dd.mm.yy"),
            time: DateFormat::parse("dd.mm.yy hh:mi:se"),
        },
        export: Formats {
            date: DateFormat::parse("yyyymmdd"),
            time: DateFormat::parse("yyyymmddhhmise"),
        },
        table: 20866,
        memo: "DBX:DBY".to_string(),
    };
    let mut kept = HashMap::new();
    config.save(&mut |key, value| {
        kept.insert(key.to_string(), value.to_string());
    });
    assert_eq!(kept["CodeDefault"], "0");
    assert_eq!(kept["D_fmt_E"], "yyyymmdd");
    assert_eq!(kept["T_fmt_V"], "hh:mi");
    assert_eq!(Config::load(&|key| kept.get(key).cloned()), config);
}

#[test]
fn odd_values_fall_back() {
    let values = HashMap::from([
        ("MaskChar", "#"),
        ("ExpSep", "abc"),
        ("CodeTable", "x"),
        ("D_fmt", "  "),
        ("MemExt", "dbf:dbt"),
    ]);
    let config = Config::load(&|key| values.get(key).map(|v| (*v).to_string()));
    assert_eq!(config.masks, ['#', '%']);
    assert_eq!(config.separator, "ab");
    assert_eq!(config.table, 0);
    assert_eq!(config.input.date.source(), "dd/mm/yyyy");
    assert_eq!(config.memo, "DBF:DBT", "upper case as LookDBF compares");
}

#[test]
fn masks_and_separator_typed() {
    assert_eq!(masks_of(""), ['?', '%']);
    assert_eq!(masks_of("*"), ['*', '%']);
    assert_eq!(separator_of(""), "│");
    assert_eq!(separator_of("B3"), "│");
    assert_eq!(separator_of(";"), ";");
    assert_eq!(separator_of("2C9"), "2C");
}
