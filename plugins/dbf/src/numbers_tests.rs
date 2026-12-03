//! LookDBF's numbers: scaled integers, their text, a field's digits, C's `%g`.

use super::*;

#[test]
fn a_number_is_read_scaled_by_its_decimals() {
    assert_eq!(scaled("12.35", 0, 3), 12350);
    assert_eq!(scaled("  -7", 0, 2), -700);
    assert_eq!(
        scaled("+1.239", 0, 2),
        123,
        "a digit past the decimals dropped"
    );
    assert_eq!(scaled(".5", 0, 1), 5);
    assert_eq!(scaled("", 9, 2), 9, "no number: the default");
    assert_eq!(scaled("   ", 9, 2), 9);
    assert_eq!(scaled("12x4", 0, 0), 12);
    assert_eq!(scaled("1.2.3", 0, 2), 120);
}

#[test]
fn a_scaled_number_is_written_right_aligned_with_its_point() {
    assert_eq!(unscaled(-1_234_500, 12, 4), "   -123.4500");
    assert_eq!(unscaled(5, 6, 2), "  0.05");
    assert_eq!(unscaled(0, 3, 0), "  0");
    assert_eq!(unscaled(123_456, 3, 0), "123456", "wider than asked");
}

#[test]
fn a_fields_digits_are_moved_by_its_decimals() {
    assert_eq!(field_scaled(b"  1.50", 2), 150);
    assert_eq!(field_scaled(b"   1.5", 2), 150);
    assert_eq!(field_scaled(b"  -42", 0), -42);
    assert_eq!(field_scaled(b"     ", 2), 0);
    assert!((field_double(b" -3.25 ") - -3.25).abs() < 1e-12);
    assert!((field_double(b"10") - 10.0).abs() < 1e-12);
}

#[test]
fn a_double_is_read_with_its_exponent() {
    assert!((double("1.5e3") - 1500.0).abs() < 1e-9);
    assert!((double(" -2.5 ") + 2.5).abs() < 1e-12);
    assert!((double("7x") - 7.0).abs() < 1e-12);
    assert_eq!(double(""), 0.0);
}

#[test]
fn general_is_cs_g() {
    assert_eq!(general(1234.5, 0, 14), "1234.5");
    assert_eq!(general(0.0001, 0, 6), "0.0001");
    assert_eq!(general(0.00001, 0, 6), "1e-05");
    assert_eq!(general(123_456_789.0, 0, 6), "1.23457e+08");
    assert_eq!(general(100.0, 8, 6), "     100");
    assert_eq!(general(-0.5, 0, 14), "-0.5");
}
