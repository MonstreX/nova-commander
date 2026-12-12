use super::*;

fn counted(bar: &str) -> (usize, usize) {
    let full = bar.chars().filter(|&c| c == '\u{2588}').count();
    let empty = bar.chars().filter(|&c| c == '\u{2591}').count();
    (full, empty)
}

/// Rounded down, never past 100, 0 of nothing; no overflow at the ends.
#[test]
fn the_percent_is_rounded_down_and_capped() {
    assert_eq!(percent(0, 0), 0);
    assert_eq!(percent(5, 0), 0, "nothing to do");
    assert_eq!(percent(0, 10), 0);
    assert_eq!(percent(1, 3), 33);
    assert_eq!(percent(2, 3), 66);
    assert_eq!(percent(199, 200), 99);
    assert_eq!(percent(10, 10), 100);
    assert_eq!(percent(11, 10), 100, "capped");
    assert_eq!(percent(u64::MAX, 1), 100);
    assert_eq!(percent(u64::MAX, u64::MAX), 100);
    assert_eq!(percent(1, u64::MAX), 0);
    assert_eq!(percent(u64::MAX / 5, u64::MAX), 20, "no overflow of done");
}

/// The bar's columns filled as the percent says, rounded down: none at 0 and 1% of 60, one at 2%, all
/// at 100% and past it.
#[test]
fn the_bar_fills_its_width() {
    assert_eq!(counted(&bar(0, 60)), (0, 60));
    assert_eq!(counted(&bar(1, 60)), (0, 60));
    assert_eq!(counted(&bar(2, 60)), (1, 59));
    assert_eq!(counted(&bar(50, 60)), (30, 30));
    assert_eq!(counted(&bar(99, 60)), (59, 1));
    assert_eq!(counted(&bar(100, 60)), (60, 0));
    assert_eq!(counted(&bar(150, 60)), (60, 0), "never past its width");
    assert_eq!(counted(&bar(u64::MAX, 60)), (60, 0));
    assert_eq!(bar(50, 4), "\u{2588}\u{2588}\u{2591}\u{2591}");
}

/// The percent after a bar five columns shorter, right-aligned in four columns; past 100 shown as 100.
#[test]
fn the_percent_follows_its_bar() {
    let half = bar_with_percent(50, 48);
    assert_eq!(half.chars().count(), 48);
    assert_eq!(counted(&half), (21, 22));
    assert!(half.ends_with("  50%"), "{half}");
    assert!(bar_with_percent(0, 65).ends_with("   0%"));
    assert_eq!(counted(&bar_with_percent(0, 65)), (0, 60));
    let past = bar_with_percent(120, 10);
    assert_eq!(past, "\u{2588}\u{2588}\u{2588}\u{2588}\u{2588} 100%");
    assert_eq!(
        bar_with_percent(30, 3),
        "  30%",
        "too narrow: the percent alone"
    );
}
