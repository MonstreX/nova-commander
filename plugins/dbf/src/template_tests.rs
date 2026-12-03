//! The configuration applied to a table and its template beside it.

use super::*;
use crate::fixture::sample;
use crate::look::Options;
use crate::value::Formats;

#[test]
fn the_configuration_applies_unless_the_command_line_said_otherwise() {
    let (_dir, mut look) = sample(Options::default());
    let config = Config {
        win: false,
        line_nums: true,
        masks: ['_', '*'],
        separator: ";".to_string(),
        table: 20866,
        ..Config::default()
    };
    look.apply(&config, false);
    assert!(look.coding.dos && look.options.line_nums);
    assert_eq!(look.coding.table, Some(20866));
    assert_eq!(look.find.sample.masks, ['_', '*']);
    assert_eq!(look.export.sep, ";");
    look.options.dos = true;
    look.apply(&Config::default(), false);
    assert!(
        look.coding.dos,
        "/d over the configuration as a table opens"
    );
    look.apply(&Config::default(), true);
    assert!(!look.coding.dos, "Alt+F1: the configuration's");
    assert!(!look.options.line_nums);
}

/// The owner after alpha.10: as a table opens, the coding its header's language driver names goes over
/// the configuration's default (a DOS table no longer garbled until F8); `/d` still DOS, Alt+F1 the
/// configuration's, an id naming none the default.
#[test]
fn the_coding_the_header_names_goes_over_the_default() {
    let (_dir, mut look) = sample(Options::default());
    let windows = Config::default();
    let dos = Config {
        win: false,
        ..Config::default()
    };
    look.table.header.language = 0x65;
    look.apply(&windows, false);
    assert!(
        look.coding.dos,
        "866 named: DOS though Windows' is the default"
    );
    look.table.header.language = 0xC9;
    look.apply(&dos, false);
    assert!(
        !look.coding.dos,
        "1251 named: Windows' though DOS' is the default"
    );
    look.table.header.language = 0;
    look.apply(&dos, false);
    assert!(look.coding.dos, "none named: the default");
    look.apply(&windows, false);
    assert!(!look.coding.dos);
    look.table.header.language = 0xC9;
    look.options.dos = true;
    look.apply(&windows, false);
    assert!(look.coding.dos, "/d over the header");
    look.options.dos = false;
    look.table.header.language = 0x65;
    look.apply(&windows, true);
    assert!(!look.coding.dos, "Alt+F1: the configuration's");
}

/// The language drivers' ids of DOS' pages.
#[test]
fn the_language_drivers_name_dos_pages() {
    use crate::look::dos_by_language;
    assert_eq!(dos_by_language(0x65), Some(true), "866");
    assert_eq!(dos_by_language(0x26), Some(true), "866 (Russian OEM)");
    assert_eq!(dos_by_language(0x01), Some(true), "437");
    assert_eq!(dos_by_language(0x02), Some(true), "850");
    assert_eq!(dos_by_language(0x64), Some(true), "852");
    assert_eq!(dos_by_language(0x88), Some(true), "857");
}

/// The language drivers' ids of Windows' pages, none for the rest.
#[test]
fn the_language_drivers_name_windows_pages_or_none() {
    use crate::look::dos_by_language;
    assert_eq!(dos_by_language(0xC9), Some(false), "1251");
    assert_eq!(dos_by_language(0x03), Some(false), "1252");
    assert_eq!(dos_by_language(0x57), Some(false), "ANSI");
    assert_eq!(dos_by_language(0xC8), Some(false), "1250");
    assert_eq!(dos_by_language(0xCC), Some(false), "1257");
    assert_eq!(dos_by_language(0x00), None, "none named");
    assert_eq!(dos_by_language(0x13), None, "932: both ways");
    assert_eq!(dos_by_language(0x4D), None, "936");
    assert_eq!(dos_by_language(0x04), None, "Mac");
    assert_eq!(dos_by_language(0xCD), None);
}

#[test]
fn a_template_brings_its_columns_flags_and_search_back() {
    let (_dir, mut look) = sample(Options::default());
    look.key("Ctrl+Right");
    look.key("Shift+Left");
    look.key("Down");
    look.coding.dos = true;
    look.autosave = true;
    look.find.sample.text = "Iv=an;ov".to_string();
    look.find.sample.all = true;
    look.find.conditions = Some(Conditions {
        first: Condition {
            field: 1,
            relation: 2,
            text: "5".to_string(),
        },
        operator: 1,
        second: Condition {
            field: 0,
            relation: 0,
            text: "P%".to_string(),
        },
    });
    look.input = Formats {
        date: DateFormat::parse("yyyy.mm.dd"),
        time: DateFormat::parse("hh:mi"),
    };
    let text = look.template();
    let (_other, mut fresh) = sample(Options::default());
    assert!(fresh.restore(&text), "{text}");
    assert_eq!(fresh.columns.shown, look.columns.shown);
    assert_eq!(fresh.columns.current, look.columns.current);
    assert_eq!(fresh.records.current(), Some(2));
    assert_eq!(fresh.flags(), look.flags());
    assert_eq!(fresh.find, look.find);
    assert_eq!(fresh.input, look.input);
    assert_eq!(fresh.template(), text);
}

#[test]
fn a_template_of_another_table_is_refused() {
    let (_dir, mut look) = sample(Options::default());
    let before = look.columns.clone();
    let ours = |text: &str| format!("{SIGNATURE}\n{text}");
    assert!(!look.restore(&ours("fields=9\nshown=0;5;0;41\n")));
    assert!(!look.restore(&ours("column=1\n")), "no count");
    assert!(
        !look.restore(&ours("fields=2\nshown=7;5;0;41\n")),
        "no such field"
    );
    assert!(
        !look.restore(&ours("fields=2\nshown=0;5;0;4\n")),
        "a bad name"
    );
    assert!(
        !look.restore(&ours("fields=2\nsample=1;XY\n")),
        "a bad sample"
    );
    assert!(!look.restore("fields=2\n"), "not ours: no signature");
    assert_eq!(look.columns, before);
    assert!(
        look.restore(&ours("fields=2\nunknown=1\n")),
        "unknown values skipped"
    );
}

/// Review I1: another program's `<table>.tmp` is neither deleted nor written over.
#[test]
fn another_programs_tmp_file_is_left_alone() {
    let (_dir, mut look) = sample(Options::default());
    let path = look.template_path();
    std::fs::write(&path, "fields=5\n").unwrap();
    look.load_template();
    assert!(path.exists(), "kept");
    assert!(look.save_template().is_err());
    look.delete_template();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "fields=5\n");
    std::fs::remove_file(&path).unwrap();
    look.save_template().unwrap();
    look.delete_template();
    assert!(!path.exists(), "ours deleted");
}

/// Review I1: a template of ours starts with its signature line, is written over by the next save, is
/// kept when it restores, and Ctrl+F6 with none there does nothing.
#[test]
fn a_template_of_ours_is_signed_rewritten_and_kept() {
    let (_dir, mut look) = sample(Options::default());
    let path = look.template_path();
    assert_eq!(look.template().lines().next(), Some(SIGNATURE));
    look.delete_template();
    assert!(!path.exists(), "none there: nothing made");
    look.save_template().unwrap();
    let first = std::fs::read_to_string(&path).unwrap();
    assert!(first.starts_with(&format!("{SIGNATURE}\n")), "{first:?}");
    look.coding.dos = !look.coding.dos;
    look.save_template().expect("ours is written over");
    let second = std::fs::read_to_string(&path).unwrap();
    assert_ne!(first, second, "the new state written");
    look.load_template();
    assert!(path.exists(), "a template that restores is kept");
    std::fs::write(&path, format!("{SIGNATURE}\nfields=9\n")).unwrap();
    look.load_template();
    assert!(!path.exists(), "ours of another table: deleted");
}

#[test]
fn templates_are_saved_loaded_and_released() {
    let (_dir, mut look) = sample(Options::default());
    look.entry = look.flags();
    look.key("Shift+Del");
    look.coding.dos = true;
    look.save_template().unwrap();
    let path = look.template_path();
    assert_eq!(path.extension().unwrap(), "tmp");
    let (_other, mut fresh) = sample(Options::default());
    fresh.table.path.clone_from(&look.table.path);
    fresh.load_template();
    assert_eq!(fresh.columns.shown.len(), 1);
    assert!(fresh.coding.dos);
    look.release();
    assert_eq!(look.columns.shown.len(), 2, "the columns anew");
    assert!(!look.coding.dos, "the flags as it opened");
    std::fs::write(&path, format!("{SIGNATURE}\nfields=5\n")).unwrap();
    fresh.load_template();
    assert!(!path.exists(), "another table's template deleted");
}
