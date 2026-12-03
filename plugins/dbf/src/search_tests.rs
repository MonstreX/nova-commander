//! The search over the table.

use super::*;
use crate::find::{Condition, Conditions};
use crate::fixture::sample;
use crate::look::Options;

fn plain(field: &Field, text: &str) -> Vec<u8> {
    let _ = field;
    text.bytes().collect()
}

#[test]
fn the_next_find_goes_down_the_current_column_or_all_fields() {
    let (_dir, mut look) = sample(Options::default());
    look.find.sample.text = "rov".to_string();
    assert!(look.find_next());
    assert_eq!(look.current_record(), Some(2));
    assert!(!look.find_next(), "no more");
    assert_eq!(look.current_record(), Some(2));
    look.records.to_first();
    look.find.sample = Sample {
        text: "333".to_string(),
        all: true,
        ..Sample::default()
    };
    assert!(look.find_next());
    assert_eq!((look.current_record(), look.columns.current), (Some(3), 1));
    assert_eq!(look.search_label(), "A‼<333>");
}

#[test]
fn an_inverted_sample_finds_fields_without_it() {
    let (_dir, mut look) = sample(Options::default());
    look.find.sample = Sample {
        text: "ov".to_string(),
        invert: true,
        ..Sample::default()
    };
    assert!(look.find_next());
    assert_eq!(look.current_record(), Some(3));
}

#[test]
fn conditions_find_and_mark_records() {
    let (_dir, mut look) = sample(Options::default());
    look.find.conditions = Some(Conditions {
        first: Condition {
            field: 1,
            relation: 2,
            text: "5".to_string(),
        },
        operator: 1,
        second: Condition {
            field: 0,
            relation: 1,
            text: "Petrov".to_string(),
        },
    });
    assert_eq!(look.search_label(), "(SUM > 5) AND (NAME <> Petrov)");
    assert!(look.find_next());
    assert_eq!(look.current_record(), Some(3));
    look.records.to_first();
    if let Some(conditions) = &mut look.find.conditions {
        conditions.operator = 2;
    }
    assert_eq!(look.mark_found(true), 3, "22 > 5 or not Petrov");
    assert_eq!(look.records.marked(), 3);
    look.find.conditions = None;
    look.find.sample.text = "ivan".to_string();
    assert_eq!(look.mark_found(false), 1);
    assert!(!look.records.is_marked(1) && look.records.is_marked(2));
}

#[test]
fn matches_are_replaced_in_the_scope() {
    let (_dir, mut look) = sample(Options::default());
    look.find.sample.text = "ov".to_string();
    let start = Spot {
        record: 1,
        column: 0,
        place: 0,
    };
    let (spot, len) = look.match_from(start, Scope::All).unwrap();
    assert_eq!((spot, len), (Spot { place: 4, ..start }, 2));
    assert_eq!(look.replaced(spot, len, "a").unwrap().0, "Ivana");
    look.records.set_mark(2, true);
    assert_eq!(
        look.replace_all(start, Scope::Unmarked, "OFF", &plain),
        Ok(1)
    );
    assert_eq!(
        look.record(1).unwrap()[1..11].to_vec(),
        b"IvanOFF   ".to_vec()
    );
    assert_eq!(
        look.record(2).unwrap()[1..7].to_vec(),
        b"Petrov".to_vec(),
        "marked"
    );
    assert_eq!(look.replace_all(start, Scope::All, "a?", &plain), Ok(1));
    assert_eq!(
        look.record(2).unwrap()[1..11].to_vec(),
        b"Petrav    ".to_vec()
    );
}
