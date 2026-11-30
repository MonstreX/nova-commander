//! FAR's progress dialogs of the background tasks: copy (`far/copy_progress.cpp`: the file and where it
//! goes, its bar, the totals with their bar, the time, the time left and the speed) and delete
//! (`far/delete.cpp` `delete_progress`: the object, the count, the total bar when counted) and attributes
//! (`far/setattr.cpp` `setarttr_progress`, so spelled there: the object changed now); under them
//! the buttons ADR-0010 adds: Background, Pause (Continue), Cancel. And the window of F3's count
//! (`far/stddlg.cpp` `dirinfo_progress`).

use crate::lang::msg;
use std::time::Duration;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear};

use super::separator;
use super::size_format::group_digits;
use super::theme;
use super::vmenu;
use crate::app::form::{Control, Form, Item};
use crate::app::{
    AttributesProgress, BACKGROUND, CANCEL, DeleteProgress, FolderCount, PAUSE, Task, TaskKind,
    TaskStatus, TransferProgress as Progress,
};
use crate::platform;

/// FAR's `DlgW`; the height follows the rows, with two more for the buttons.
const WIDTH: u16 = 76;
/// The items' width: from column 5 to `DlgW - 6`.
const CANVAS: usize = WIDTH as usize - 10;
/// FAR's `dirinfo_progress` `DlgH`.
const COUNT_HEIGHT: u16 = 9;
/// What `make_progressbar` leaves for the percent after the bar.
const PERCENT_WIDTH: usize = 5;
/// The block going to and fro in a bar whose total is not known yet.
const BUSY_BLOCK: usize = 12;
/// How long the block stands on a column.
const BUSY_STEP: Duration = Duration::from_millis(50);

/// Draws the progress dialog; returns where it and its buttons are, for the mouse.
pub fn draw(frame: &mut Frame, area: Rect, task: &Task, focus: usize) -> crate::app::DialogArea {
    let elapsed = task.elapsed();
    // A paused task's block stands at the start of its bar.
    let moment = if task.status() == TaskStatus::Running {
        elapsed
    } else {
        Duration::ZERO
    };
    let (title, rows) = match task.kind {
        TaskKind::Delete => (
            msg!(DeleteTitle, "Delete").text(),
            delete_lines(&task.deletion(), moment),
        ),
        TaskKind::Attributes => (
            msg!(SetAttrTitle, "Attributes").text(),
            attributes_lines(&task.attributes()),
        ),
        TaskKind::Move => (
            msg!(MoveDlgTitle, "Rename/Move").text(),
            lines(&task.progress(), true, (elapsed, moment)),
        ),
        // FAR shows links being made in its copy progress.
        TaskKind::Copy | TaskKind::Link => (
            msg!(CopyDlgTitle, "Copy").text(),
            lines(&task.progress(), false, (elapsed, moment)),
        ),
    };
    draw_dialog(frame, area, title, rows, (task.is_paused(), focus))
}

/// F3's count, FAR's window to the column: what is scanned, a separator, the objects and the bytes.
pub fn draw_folder_count(frame: &mut Frame, area: Rect, count: &FolderCount) {
    let (rect, inside) = open_window(
        frame,
        area,
        msg!(DirInfoViewTitle, "View").text(),
        COUNT_HEIGHT,
    );
    write_rows(frame.buffer_mut(), rect, inside, folder_count_lines(count));
}

fn folder_count_lines(count: &FolderCount) -> Vec<Row> {
    let separator = platform::locale::number_format().thousands_separator;
    vec![
        Row::Text(msg!(ScanningFolder, "Scanning the folder").to_string()),
        // A dialog's text item is cut at its right end.
        Row::Text(count.folder.chars().take(CANVAS).collect()),
        Row::Separator(String::new()),
        Row::Text(plain_counter(
            msg!(CopyFilesTotalInfo, "Files:").text(),
            &group_digits(count.items, separator),
        )),
        Row::Text(plain_counter(
            msg!(CopyBytesTotalInfo, "Bytes:").text(),
            &group_digits(count.bytes, separator),
        )),
    ]
}

/// The box of a dialog `height` rows high, centred, with its shadow: the window's rectangle and the
/// frame's, inset as FAR's are.
fn open_window(frame: &mut Frame, area: Rect, title: &str, height: u16) -> (Rect, Rect) {
    let width = WIDTH.min(area.width);
    let height = height.min(area.height);
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    let style = theme::dialog(false);
    frame.render_widget(Clear, rect);
    frame.render_widget(Block::new().style(style), rect);
    let inside = Rect::new(
        rect.x + 3,
        rect.y + 1,
        rect.width.saturating_sub(6),
        rect.height.saturating_sub(2),
    );
    let block = Block::bordered()
        .border_set(theme::look().dialog_frame.set())
        .style(style)
        .title(Line::styled(format!(" {title} "), theme::dialog_title()).centered());
    frame.render_widget(block, inside);
    vmenu::draw_shadow(frame.buffer_mut(), rect, area);
    (rect, inside)
}

/// The rows from the window's second one down, as many as its frame holds.
fn write_rows(buffer: &mut Buffer, rect: Rect, inside: Rect, rows: Vec<Row>) {
    let style = theme::dialog(false);
    for (row, line) in (2u16..).zip(rows) {
        if row >= rect.height.saturating_sub(2) {
            break;
        }
        match line {
            Row::Text(text) => buffer.set_string(rect.x + 5, rect.y + row, text, style),
            Row::Separator(title) => {
                separator::draw(
                    buffer,
                    inside,
                    rect.y + row,
                    (false, &title, None),
                    theme::dialog(false),
                );
            }
        }
    }
}

/// The dialog's box, its rows from the second one down, a separator and the buttons.
fn draw_dialog(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    mut lines: Vec<Row>,
    buttons: (bool, usize),
) -> crate::app::DialogArea {
    let shadow_buttons = theme::look().buttons == theme::Buttons::Shadow;
    lines.push(Row::Separator(String::new()));
    let buttons_row = 2 + u16::try_from(lines.len()).unwrap_or(0);
    let full_height = buttons_row + 3;
    let (rect, inside) = open_window(frame, area, title, full_height + u16::from(shadow_buttons));
    let buffer = frame.buffer_mut();
    write_rows(buffer, rect, inside, lines);
    let (paused, focus) = buttons;
    let form = button_form(paused, focus, buttons_row, full_height);
    let controls = super::form::draw_buttons(buffer, &form, rect, shadow_buttons);
    crate::app::DialogArea {
        frame: super::form::cells(rect),
        controls,
    }
}

/// The buttons as a form's centred group, so they look as every dialog's buttons do.
fn button_form(paused: bool, focus: usize, row: u16, height: u16) -> Form {
    let button = |label: &str, default| Control::Button {
        label: label.to_string(),
        default,
    };
    let mut items = vec![Item::new(0, 0, Control::Separator); 3];
    items[BACKGROUND] = Item::new(
        0,
        row,
        button(msg!(FindBackground, "&Background").text(), true),
    );
    let pause = if paused {
        msg!(TrContinue, "C&ontinue").text()
    } else {
        msg!(TrPause, "&Pause").text()
    };
    items[PAUSE] = Item::new(0, row, button(pause, false));
    items[CANCEL] = Item::new(0, row, button(msg!(HCancel, "&Cancel").text(), false));
    let mut form = Form::new("", WIDTH, height, items);
    form.focus = focus;
    form
}

enum Row {
    Text(String),
    /// A line across the box with a title in its middle.
    Separator(String),
}

/// The rows from the second one down, as FAR lays them out. `times`: how long the task runs, and the
/// moment of the bar's block.
fn lines(progress: &Progress, move_: bool, times: (Duration, Duration)) -> Vec<Row> {
    let (elapsed, moment) = times;
    let file_percent = match progress.verified {
        Some(compared) => percent(compared, progress.file_size),
        None => percent(progress.file_done, progress.file_size),
    };
    let total_bar = if progress.totals_known {
        let (done, total) = progress.amounts();
        bar(percent(done, total))
    } else {
        busy_bar(moment)
    };
    let files_total = progress.files_total.max(progress.files_done);
    let bytes_total = progress.bytes_total.max(progress.bytes_done);
    vec![
        Row::Text(heading(progress, move_).to_string()),
        Row::Text(fit_path(&progress.source.to_string())),
        Row::Text(crate::lang::msg!(CopyTo, "to").to_string()),
        Row::Text(fit_path(&progress.target.to_string())),
        Row::Text(bar(file_percent)),
        Row::Separator(msg!(CopyDlgTotal, "Total").to_string()),
        Row::Text(counter(
            msg!(CopyFilesTotalInfo, "Files:").text(),
            progress.files_done,
            files_total,
            progress.totals_known,
        )),
        Row::Text(counter(
            msg!(CopyBytesTotalInfo, "Bytes:").text(),
            progress.bytes_done,
            bytes_total,
            progress.totals_known,
        )),
        Row::Text(total_bar),
        Row::Separator(String::new()),
        Row::Text(stats(progress, elapsed)),
    ]
}

fn heading(progress: &Progress, move_: bool) -> &'static str {
    match (progress.verified, move_) {
        (Some(_), _) => msg!(TrVerifyingTheFile, "Verifying the file").text(),
        (None, true) => msg!(CopyMoving, "Moving the file").text(),
        (None, false) => msg!(CopyCopying, "Copying the file").text(),
    }
}

/// FAR's "Deleting" rows: what is deleted, the count; with the totals counted (`DelShowTotal`) the
/// count is `done / total` and the total bar follows.
fn delete_lines(progress: &DeleteProgress, moment: Duration) -> Vec<Row> {
    let mut rows = vec![
        Row::Text(msg!(Deleting, "Deleting the file or folder").to_string()),
        Row::Text(fit_name(&progress.current)),
        Row::Separator(String::new()),
    ];
    if progress.total == 0 {
        let separator = platform::locale::number_format().thousands_separator;
        let value = group_digits(progress.done, separator);
        rows.push(Row::Text(plain_counter(
            msg!(CopyFilesTotalInfo, "Files:").text(),
            &value,
        )));
    } else {
        let total = progress.total.max(progress.done);
        rows.push(Row::Text(counter(
            msg!(CopyFilesTotalInfo, "Files:").text(),
            progress.done,
            total,
            progress.totals_known,
        )));
        rows.push(Row::Text(if progress.totals_known {
            bar(percent(progress.done, total))
        } else {
            busy_bar(moment)
        }));
    }
    rows
}

/// FAR's `setattr_progress`: what is changed now, nothing counted.
fn attributes_lines(progress: &AttributesProgress) -> Vec<Row> {
    vec![
        Row::Text(msg!(SetAttrSetting, "Setting file attributes for").to_string()),
        Row::Text(fit_name(&progress.current)),
    ]
}

/// FAR's `make_progressbar`: `█` done, `░` to go, ` 35%` at the end.
fn bar(percent: u64) -> String {
    let label = format!(" {percent:3}%");
    let size = CANVAS - PERCENT_WIDTH;
    let done = usize::try_from(percent.min(100)).unwrap_or(0) * size / 100;
    format!("{}{}{label}", "█".repeat(done), "░".repeat(size - done))
}

/// The total bar while the total is still being counted (owner's): against a total that grows a percent
/// would jump back and forth, so a block goes to and fro instead, with no percent after it.
fn busy_bar(moment: Duration) -> String {
    let size = CANVAS - PERCENT_WIDTH;
    let at = busy_position(size - BUSY_BLOCK, moment);
    format!(
        "{}{}{}{}",
        "░".repeat(at),
        "█".repeat(BUSY_BLOCK),
        "░".repeat(size - BUSY_BLOCK - at),
        " ".repeat(PERCENT_WIDTH)
    )
}

/// Where the block stands at `moment`, of `room` + 1 places: to the end and back.
pub(super) fn busy_position(room: usize, moment: Duration) -> usize {
    if room == 0 {
        return 0;
    }
    let steps = usize::try_from(moment.as_millis() / BUSY_STEP.as_millis()).unwrap_or(0);
    let step = steps % (2 * room);
    step.min(2 * room - step)
}

fn percent(done: u64, total: u64) -> u64 {
    if total == 0 {
        return if done == 0 { 0 } else { 100 };
    }
    (u128::from(done.min(total)) * 100 / u128::from(total)) as u64
}

/// FAR's `FormatCounter`: the label, then `done / total` to the right; `…` after a total still being
/// counted (the owner's addition: the count runs beside the operation, never before it).
fn counter(label: &str, done: u64, total: u64, known: bool) -> String {
    let separator = platform::locale::number_format().thousands_separator;
    let more = if known { "" } else { "…" };
    let value = format!(
        "{} / {}{more}",
        group_digits(done, separator),
        group_digits(total, separator)
    );
    let label = format!("{label:7}");
    let width = CANVAS - 5 - label.chars().count();
    format!("{label}{value:>width$}")
}

/// FAR's `FormatCounter` with no total: the label, then the value to the right.
fn plain_counter(label: &str, value: &str) -> String {
    let label = format!("{label:7}");
    let width = CANVAS - 5 - label.chars().count();
    format!("{label}{value:>width$}")
}

/// `Time: 00:00:03   Remaining: 00:00:12   5.2 MB/s`, spread over the line as FAR does.
fn stats(progress: &Progress, elapsed: Duration) -> String {
    let seconds = elapsed.as_secs_f64();
    let time = format!(
        "{} {}",
        msg!(CopyTimeInfoElapsed, "Time:"),
        hms(elapsed.as_secs())
    );
    let left = if progress.totals_known && progress.bytes_done > 0 && seconds > 0.0 {
        let to_go = progress.bytes_total.saturating_sub(progress.bytes_done) as f64;
        let rest = seconds * to_go / progress.bytes_done as f64;
        format!(
            "{} {}",
            msg!(CopyTimeInfoRemaining, "Remaining:"),
            hms(rest as u64)
        )
    } else {
        format!("{} --:--:--", msg!(CopyTimeInfoRemaining, "Remaining:"))
    };
    let speed = if seconds >= 1.0 {
        speed(progress.bytes_done as f64 / seconds)
    } else {
        String::new()
    };
    let used = time.chars().count() + 1 + left.chars().count() + 1 + speed.chars().count();
    let room = CANVAS.saturating_sub(used);
    let (first, second) = (room / 2, room - room / 2);
    let line = format!(
        "{time}{} {left}{} {speed}",
        " ".repeat(first),
        " ".repeat(second)
    );
    line.chars().take(CANVAS).collect()
}

fn hms(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

fn speed(bytes_per_second: f64) -> String {
    let units = [
        msg!(SpeedB, "B/s"),
        msg!(SpeedKb, "KB/s"),
        msg!(SpeedMb, "MB/s"),
        msg!(SpeedGb, "GB/s"),
        msg!(SpeedTb, "TB/s"),
    ];
    let mut value = bytes_per_second;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < units.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} {}", units[unit])
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

/// A long path keeps its root and its end (FAR's `copy_progress::SetNames`: `truncate_path`).
fn fit_path(path: &str) -> String {
    crate::app::text_cut::truncate_path(path, CANVAS)
}

/// The delete and attributes progress's name: as a dialog's text cuts it (FAR's `delete_progress` and
/// `setattr_progress` give it whole to a `DI_TEXT`; the dialog's `fit_to_left` cuts its end).
fn fit_name(name: &str) -> String {
    crate::app::text_cut::truncate_right(name, CANVAS)
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;
