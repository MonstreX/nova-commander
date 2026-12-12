//! A progress window's bar and its percent, as FAR's plugins draw them (arclite's `get_progress_bar_str`
//! and `calc_percent`, Integrity Checker's `ProgressBarString`, NetBox's `ProgressBar`): `█` for the part
//! done, `░` for the rest.

/// `done` of `total` in percent, rounded down, never past 100; 0 of nothing (arclite's `calc_percent`).
pub fn percent(done: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    (u128::from(done) * 100 / u128::from(total))
        .try_into()
        .unwrap_or(100)
        .min(100)
}

/// A bar of `width` columns, `percent` of them filled (rounded down; past 100 all of them).
pub fn bar(percent: u64, width: usize) -> String {
    let filled = usize::try_from(percent.min(100)).unwrap_or(100) * width / 100;
    format!(
        "{}{}",
        "\u{2588}".repeat(filled),
        "\u{2591}".repeat(width - filled)
    )
}

/// A bar of `width - 5` columns and the percent after it, right-aligned in four columns and `%`
/// (`width` columns in all; past 100 the bar full and 100 shown; under 5 columns the percent alone).
pub fn bar_with_percent(percent: u64, width: usize) -> String {
    let percent = percent.min(100);
    format!("{}{percent:4}%", bar(percent, width.saturating_sub(5)))
}

#[cfg(test)]
#[path = "progress_tests.rs"]
mod tests;
