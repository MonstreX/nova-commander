//! The window over a computation (Integrity Checker's `FileHashingProgress`): "Calculating hash (SHA-256)",
//! the file, its bar, the files and bytes done of all, the bar of all, the time taken and the speed;
//! drawn again at most every [`REDRAW`].

use std::time::{Duration, Instant};

use nc_plugin_sdk::msg;

use crate::files::shortened;

/// Integrity Checker's width of the window's lines.
pub const WIDTH: usize = 65;
/// Its least wait between two drawings.
pub const REDRAW: Duration = Duration::from_millis(50);

/// How far a computation is.
#[derive(Debug, Clone)]
pub struct Progress {
    pub algorithm: &'static str,
    pub files: usize,
    pub bytes: u64,
    /// The file at hand, from 0.
    pub file: usize,
    pub file_size: u64,
    pub file_done: u64,
    pub done: u64,
    /// `done` as the file at hand started.
    file_start: u64,
    shown: String,
    started: Instant,
    drawn: Option<Instant>,
}

impl Progress {
    pub fn new(algorithm: &'static str, files: usize, bytes: u64) -> Self {
        Self {
            algorithm,
            files,
            bytes,
            file: 0,
            file_size: 0,
            file_done: 0,
            done: 0,
            file_start: 0,
            shown: String::new(),
            started: Instant::now(),
            drawn: None,
        }
    }

    /// The next file, `index` of all, shown as `shown`.
    pub fn next_file(&mut self, index: usize, shown: &str, size: u64) {
        self.file = index;
        self.file_size = size;
        self.file_done = 0;
        self.file_start = self.done;
        self.shown = shortened(shown, WIDTH);
    }

    /// The file at hand started again (Retry).
    pub fn restart_file(&mut self) {
        self.done = self.file_start;
        self.file_done = 0;
    }

    /// A file passed over, its bytes counted as done (Compare's missing and differing sizes).
    pub fn skip(&mut self, bytes: u64) {
        self.done += bytes;
    }

    /// `bytes` more read; whether the window is due to be drawn.
    pub fn read(&mut self, bytes: u64) -> bool {
        self.file_done += bytes;
        self.done += bytes;
        let due = self.drawn.is_none_or(|at| at.elapsed() >= REDRAW);
        if due {
            self.drawn = Some(Instant::now());
        }
        due
    }

    /// The window's lines.
    pub fn lines(&self) -> Vec<String> {
        let elapsed = self.started.elapsed();
        let millis = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        let speed = self
            .done
            .saturating_mul(1000)
            .checked_div(millis)
            .unwrap_or(0);
        let files = format!("{} / {}", self.file + 1, self.files);
        let bytes = format!("{} / {}", grouped(self.done), grouped(self.bytes));
        let time = format!("{} {}", msg!(Time, "Time:").text(), duration(elapsed));
        vec![
            msg!(Calculating, "Calculating hash ({0})").fill(&[&self.algorithm]),
            self.shown.clone(),
            bar(percent(self.file_done, self.file_size)),
            "\u{1}".to_string(),
            joined(msg!(Files, "Files:").text(), &files, 5),
            joined(msg!(Bytes, "Bytes:").text(), &bytes, 5),
            bar(percent(self.done, self.bytes)),
            "\u{1}".to_string(),
            joined(&time, &format!("{}/s", short_size(speed)), 0),
        ]
    }
}

/// `done` of `total` in percent (0 for nothing to do).
pub fn percent(done: u64, total: u64) -> u64 {
    done.saturating_mul(100)
        .checked_div(total)
        .unwrap_or(0)
        .min(100)
}

/// Integrity Checker's `ProgressBarString`: `█` for the part done, `░` for the rest, the percent after.
pub fn bar(percent: u64) -> String {
    let room = WIDTH - 5;
    let full = usize::try_from(percent.min(100)).unwrap_or(100) * room / 100;
    format!(
        "{}{}{percent:4}%",
        "\u{2588}".repeat(full),
        "\u{2591}".repeat(room - full)
    )
}

/// `left` and `right` on one line of the window, `pad` blanks after `right` (`JoinProgressLine`).
pub fn joined(left: &str, right: &str, pad: usize) -> String {
    let used = left.chars().count() + right.chars().count() + pad;
    let middle = WIDTH.saturating_sub(used).max(1);
    format!("{left}{}{right}{}", " ".repeat(middle), " ".repeat(pad))
}

/// A count with its thousands parted by commas (FAR's `FFFS_COMMAS`).
pub fn grouped(count: u64) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// A size as FAR's `FFFS_FLOATSIZE` shows it: bytes, or K, M, G, T with a fraction.
pub fn short_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["", " K", " M", " G", " T"];
    let mut unit = 0;
    let mut scale: u64 = 1;
    while bytes / scale >= 1024 && unit + 1 < UNITS.len() {
        scale *= 1024;
        unit += 1;
    }
    let tenths = u128::from(bytes) * 10 / u128::from(scale);
    match unit {
        0 => format!("{bytes}"),
        _ => format!("{}.{}{}", tenths / 10, tenths % 10, UNITS[unit]),
    }
}

/// `hh:mm:ss` (`DurationToString`).
pub fn duration(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

#[cfg(test)]
#[path = "progress_tests.rs"]
mod tests;
