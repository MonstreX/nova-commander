//! Run Benchmark (Integrity Checker's `RunBenchmark`, `SelectBenchmarkParams`, `BenchmarkAlgorithm`): the
//! sums chosen, each over as many megabytes of one random block of 8 KiB as asked (1024 by default),
//! its time and speed told; Esc stops between blocks.

use std::time::{Duration, Instant};

use nc_plugin_sdk::{Closed, Dialog, DialogItem, Host, Message, msg, shown_width};

use crate::algorithm::{ALL, Algorithm, Hasher};
use crate::progress::{REDRAW, bar, percent, short_size};
use crate::run::{error_title, processing, tell};

/// The block hashed again and again.
const BLOCK: usize = 8 * 1024;
/// The megabytes offered first.
pub const DEFAULT_MEGABYTES: u64 = 1024;

/// The dialog's items: a check box per sum, then these.
pub mod item {
    pub const SIZE: usize = super::ALL.len() + 2;
    pub const OK: usize = super::ALL.len() + 5;
}

/// "Select parameters" (`SelectBenchmarkParams`): every sum on, the data's size.
pub fn dialog() -> Dialog {
    let mut items: Vec<DialogItem> = (ALL.iter().zip(2..))
        .map(|(one, y)| {
            DialogItem::check(one.name(), true).at(5, y, 5 + shown_width(one.name()) + 4, y)
        })
        .collect();
    let line = 2 + i32::try_from(ALL.len()).unwrap_or(6);
    let size_label = msg!(DataSize, "Data Size").text();
    let at = 5 + shown_width(size_label) + 1;
    items.extend([
        DialogItem::separator().at(-1, line, -1, line),
        DialogItem::text(size_label).at(5, line + 1, at - 1, line + 1),
        DialogItem::fixed("99999999", &DEFAULT_MEGABYTES.to_string()).at(
            at,
            line + 1,
            at + 7,
            line + 1,
        ),
        DialogItem::text("Mb").at(at + 9, line + 1, at + 10, line + 1),
        DialogItem::separator().at(-1, line + 2, -1, line + 2),
    ]);
    items.extend(DialogItem::ok_cancel(
        msg!(Ok, "OK").text(),
        msg!(Cancel, "Cancel").text(),
        line + 3,
    ));
    let title = msg!(SelectParams, "Select parameters").text();
    Dialog::new(title, items)
        .size(40, u32::try_from(line + 6).unwrap_or(14))
        .help("Benchmark")
        .fit_texts()
}

/// What the dialog closed by OK asks: the sums and the megabytes; none for Cancel or Esc.
pub fn from_dialog(closed: &Closed) -> Option<(Vec<Algorithm>, u64)> {
    if closed.button != Some(item::OK) {
        return None;
    }
    let chosen = (ALL.iter().enumerate())
        .filter(|(at, _)| closed.values.get(*at).is_some_and(|value| value.checked()))
        .map(|(_, one)| *one)
        .collect();
    let size = (closed.values.get(item::SIZE))
        .and_then(|value| value.text.trim().parse().ok())
        .unwrap_or(0);
    Some((chosen, size))
}

/// A block of bytes that look random (xorshift: no generator crate needed for this).
pub fn random_block() -> Vec<u8> {
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15
        ^ u64::from(
            (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH))
                .map_or(0, |since| since.subsec_nanos()),
        );
    (0..BLOCK)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[0]
        })
        .collect()
}

/// The time of `algorithm` over `bytes` of `block` again and again; `tick` is told the bytes done every
/// megabyte and answers false to stop (none then).
pub fn time_of(
    algorithm: Algorithm,
    block: &[u8],
    bytes: u64,
    tick: &mut dyn FnMut(u64) -> bool,
) -> Option<Duration> {
    let size = u64::try_from(block.len()).unwrap_or(1).max(1);
    let rounds = bytes / size;
    let started = Instant::now();
    let mut hasher = Hasher::new(algorithm);
    for round in 0..rounds {
        if round % 128 == 0 && !tick(round * size) {
            return None;
        }
        hasher.update(block);
    }
    let _ = hasher.finish();
    Some(started.elapsed())
}

/// A result's line (`"%9s : %llu ms, %s"`).
pub fn result_line(algorithm: Algorithm, taken: Duration, bytes: u64) -> String {
    let millis = u64::try_from(taken.as_millis()).unwrap_or(u64::MAX);
    let speed = bytes.saturating_mul(1000).checked_div(millis).unwrap_or(0);
    format!(
        "{:>9} : {millis} ms, {}b/s",
        algorithm.name(),
        short_size(speed)
    )
}

/// Run Benchmark.
pub fn benchmark(host: &Host) {
    let closed = host.dialog(&dialog());
    let Some((chosen, megabytes)) = from_dialog(&closed) else {
        return;
    };
    if chosen.is_empty() || megabytes == 0 {
        let text = msg!(InvalidParams, "Invalid parameters selected").text();
        tell(host, error_title(), &[text], true);
        return;
    }
    let bytes = megabytes.saturating_mul(1024 * 1024);
    let block = random_block();
    let mut lines = vec![
        format!(
            "{} {}",
            msg!(TotalSize, "Total data size:").text(),
            short_size(bytes)
        ),
        "\u{1}".to_string(),
    ];
    for algorithm in chosen {
        let text = msg!(Benchmarking, "Benchmarking {0}").fill(&[&algorithm.name()]);
        let mut drawn: Option<Instant> = None;
        // The window with the sum's bar, drawn again at most every `REDRAW`; Esc stops.
        let mut tick = |done: u64| {
            if drawn.is_none_or(|at| at.elapsed() >= REDRAW) {
                drawn = Some(Instant::now());
                host.busy(processing(), &[&text, &bar(percent(done, bytes))]);
            }
            !host.cancelled()
        };
        let Some(taken) = time_of(algorithm, &block, bytes, &mut tick) else {
            return;
        };
        lines.push(result_line(algorithm, taken, bytes));
    }
    let shown: Vec<&str> = lines.iter().map(String::as_str).collect();
    let title = msg!(CalcComplete, "Calculation complete").text();
    let message = Message::new(title, &shown)
        .left_align()
        .buttons(&[msg!(Ok, "OK").text()]);
    let _ = host.show(&message);
}

#[cfg(test)]
#[path = "benchmark_tests.rs"]
mod tests;
