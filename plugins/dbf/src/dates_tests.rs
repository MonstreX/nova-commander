//! LookDBF's date formats: parsed, shown, read back; Visual FoxPro's Julian days.

use super::*;

fn stamp(year: u32, month: u32, day: u32) -> Stamp {
    Stamp {
        year,
        month,
        day,
        ..Stamp::default()
    }
}

#[test]
fn the_default_formats_are_as_wide_as_lookdbf_shows_them() {
    let date = DateFormat::parse("dd/mm/yyyy");
    let time = DateFormat::parse("dd/mm/yyyy-hh:mi:se");
    assert_eq!((date.width(), time.width()), (10, 19));
    assert_eq!(date.source(), "dd/mm/yyyy");
    assert_eq!(DateFormat::parse("DD.MM.YY").source(), "dd.mm.yy");
    assert_eq!(DateFormat::parse("hh:mi:se.ii").width(), 11);
}

#[test]
fn a_stamp_is_shown_in_the_format_and_an_empty_one_as_blanks() {
    let time = DateFormat::parse("dd/mm/yyyy-hh:mi:se.iii");
    let mut when = stamp(2026, 12, 3);
    when.hour = 9;
    when.minute = 5;
    when.second = 7;
    when.milli = 42;
    assert_eq!(time.show(&when), "03/12/2026-09:05:07.042");
    assert_eq!(DateFormat::parse("yy i").show(&when), "26 0");
    assert_eq!(DateFormat::parse("ii").show(&stamp(2026, 1, 1)), "00");
    assert_eq!(DateFormat::parse("dd.mm").show(&Stamp::default()), "  .  ");
}

#[test]
fn a_fields_digits_are_shown_in_the_format() {
    let date = DateFormat::parse("dd/mm/yyyy");
    assert_eq!(date.show_digits(b"20261203"), "03/12/2026");
    assert_eq!(date.show_digits(b"        "), "  /  /    ");
    assert_eq!(
        DateFormat::parse("yy-mm hh.iii").show_digits(b"20261203"),
        "26-12   .000"
    );
}

#[test]
fn a_typed_date_is_read_with_lookdbfs_defaults() {
    let date = DateFormat::parse("dd/mm/yyyy");
    assert_eq!(date.read("03/12/2026"), Some(stamp(2026, 12, 3)));
    assert_eq!(date.read("31/02/2026"), None, "no such day");
    assert_eq!(date.read("29/02/2024"), Some(stamp(2024, 2, 29)));
    let short = DateFormat::parse("dd.mm.yy");
    assert_eq!(short.read("01.01.51"), Some(stamp(1951, 1, 1)));
    assert_eq!(short.read("01.01.50"), Some(stamp(2050, 1, 1)));
    assert_eq!(DateFormat::parse("mm").read("07"), Some(stamp(2000, 7, 1)));
    let time = DateFormat::parse("hh:mi:se.ii");
    let read = time.read("23:59:58.12").unwrap();
    assert_eq!(
        (read.hour, read.minute, read.second, read.milli),
        (23, 59, 58, 120)
    );
}

#[test]
fn julian_days_go_both_ways() {
    assert_eq!(of_julian(2_451_545, 0), stamp(2000, 1, 1));
    assert_eq!(of_julian(2_299_161, 0), stamp(1582, 10, 15));
    let mut when = stamp(1899, 12, 31);
    when.hour = 13;
    when.milli = 500;
    let (day, millis) = to_julian(&when);
    assert_eq!(of_julian(day, millis), when);
    assert_eq!(of_julian(0, 5), Stamp::default());
    let late = of_julian(2_451_545, 90_000_000);
    assert_eq!(late, stamp(2000, 1, 1), "a time past a day: none");
}

#[test]
fn digits_that_are_not_a_date_are_none() {
    assert_eq!(of_digits(b"20261203"), Some(stamp(2026, 12, 3)));
    assert_eq!(of_digits(b"        "), None);
    assert_eq!(of_digits(b"20261340"), None);
    let time = of_digits(b"20261203235958").unwrap();
    assert_eq!((time.hour, time.minute, time.second), (23, 59, 58));
}
