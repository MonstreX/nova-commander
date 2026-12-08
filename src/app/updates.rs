//! Options > "Check for updates" (ADR-0036): the program's releases read under a waiting window (Esc),
//! then "the newest version" or the new one, each in the updater's window (`update_form`: its notes
//! scrolled, its page's link copied or opened), Update offered when the report is all met. Update
//! downloads its package under a window with the percent bar (Esc), checks, unpacks and puts it in place,
//! then tells the new version starts with the next start (Exit now / Later).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{SystemTime, UNIX_EPOCH};

use super::App;
use super::delete::wrapped;
use super::dialog::{ConfirmAction, Dialog, FormAction};
use super::options_pages::Field;
use super::update_form::{self, Shown};
use crate::lang::msg;
use crate::update::{self, Release, ready};

/// How an update ended, sent by its work.
pub(super) type Outcome = mpsc::Receiver<(io::Result<()>, Release)>;

/// The width an updater's error is wrapped to.
const WIDTH: usize = 70;

/// The updater's windows' title.
fn title() -> &'static str {
    msg!(UpdTitle, "Updates").text()
}

#[cfg(not(test))]
fn releases() -> update::Source {
    update::github()
}

#[cfg(not(test))]
fn program_dir() -> io::Result<PathBuf> {
    crate::settings::program_dir()
}

#[cfg(test)]
thread_local! {
    /// The releases' address this test's thread reads (its own server's `/releases`; its web pages
    /// under `/web`).
    pub(super) static TEST_RELEASES: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// The program's folder this test's thread updates (its own).
    pub(super) static TEST_PROGRAM: std::cell::RefCell<PathBuf> = const { std::cell::RefCell::new(PathBuf::new()) };
}

#[cfg(test)]
fn releases() -> update::Source {
    let url = TEST_RELEASES.with(|url| url.borrow().clone());
    assert!(
        !url.is_empty(),
        "a test reads its own server, never {}",
        update::RELEASES
    );
    let web = format!("{}/web", url.trim_end_matches("/releases"));
    update::Source { api: url, web }
}

#[cfg(test)]
fn program_dir() -> io::Result<PathBuf> {
    let program = TEST_PROGRAM.with(|program| program.borrow().clone());
    assert!(program.is_absolute(), "a test updates its own folder only");
    Ok(program)
}

/// System > "Check for updates once a day" (ADR-0036; the program's own, off).
pub(super) fn daily_field() -> Field {
    Field::Check {
        label: msg!(ConfigCheckUpdatesDaily, "Check for &updates once a day").text(),
        get: |app| app.prefs.check_updates_daily,
        set: |app, on| app.prefs.check_updates_daily = on,
    }
}

/// Today: days since 1970 (UTC).
fn today() -> u64 {
    (SystemTime::now().duration_since(UNIX_EPOCH)).map_or(0, |since| since.as_secs() / 86_400)
}

/// Whether the day kept in `file` is not `today`; then `today` is kept there (a check that fails is
/// not tried again that day).
fn due(file: &Path, today: u64) -> bool {
    let kept = std::fs::read_to_string(file).ok();
    if kept.and_then(|text| text.trim().parse::<u64>().ok()) == Some(today) {
        return false;
    }
    let _ = file.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(file, today.to_string());
    true
}

impl App {
    /// At start, with System > "Check for updates once a day" on and no check yet today (the day kept
    /// in `file`): the releases read in the background, a newer one offered once the screen is free;
    /// nothing told when there is none or the check fails.
    pub fn start_daily_update_check(&mut self, file: &Path) {
        if !self.prefs.check_updates_daily || !due(file, today()) {
            return;
        }
        let url = releases();
        let (sender, found) = mpsc::channel();
        std::thread::spawn(move || {
            if let Ok(Some(release)) = update::newest(&url, &update::this_version(), &|| false) {
                let _ = sender.send(release);
            }
        });
        self.work.daily_update = Some(found);
    }

    /// The main loop's step: an update's end told (after Esc let its window go), the daily check's
    /// release offered, each when no dialog is up and no work runs.
    pub(super) fn pump_updates(&mut self) -> bool {
        if self.screen_busy() {
            return false;
        }
        self.tell_outcome() || self.pump_daily_update()
    }

    /// The daily check's newer release offered when no dialog is up and no work runs.
    fn pump_daily_update(&mut self) -> bool {
        let Some(found) = (!self.screen_busy())
            .then_some(self.work.daily_update.as_ref())
            .flatten()
        else {
            return false;
        };
        match found.try_recv() {
            Ok(release) => {
                self.work.daily_update = None;
                // Not asked for: Enter typed for something else at that moment does not update.
                self.offer_update(release, 1);
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.work.daily_update = None;
                false
            }
        }
    }

    /// Options > "Check for updates".
    pub(super) fn check_for_updates(&mut self) {
        let url = releases();
        let lines = vec![msg!(UpdChecking, "Checking for updates\u{2026}").to_string()];
        self.wait_for_stoppable(lines, move || {
            let stop = crate::vfs::stop::current();
            let found = update::check(&url, &update::this_version(), &|| {
                stop.load(Ordering::Relaxed)
            });
            Box::new(move |app: &mut App| app.tell_found(found))
        });
    }

    /// What the check found told.
    fn tell_found(&mut self, found: io::Result<update::Checked>) {
        match found {
            Err(error) if crate::platform::net::is_stopped(&error) => self.show_stopped(),
            Err(error) => {
                let text = msg!(
                    UpdCheckFailed,
                    "The releases could not be read from GitHub: {0}"
                );
                self.show_update_error(&text.fill(&[&error]));
            }
            Ok(update::Checked {
                newer: Some(release),
                ..
            }) => self.offer_update(release, 0),
            Ok(update::Checked { newer: None, this }) => {
                let shown = newest_shown(this.as_ref(), self.layout.width);
                self.show_update_form(shown, None, 0);
            }
        }
    }

    /// A newer release told with what its update needs checked (U8i): Update offered when all are met
    /// (`focused` 0: it focused, else Cancel), else the report with what to put right marked.
    pub(super) fn offer_update(&mut self, release: Release, focused: usize) {
        let program = program_dir();
        let checks = ready::checks(&release, program.as_deref());
        let (text, notes) = update_form::text_widths(self.layout.width);
        let mut report = vec![msg!(UpdReadyTitle, "Before the update:").to_string()];
        for check in &checks {
            let mark = if check.met { "\u{221A} " } else { "\u{D7} " };
            report.extend(hanging(mark, &check.text, text));
        }
        let met = ready::all_met(&checks);
        if !met {
            let told = msg!(
                UpdNotReady,
                "The update cannot be installed until the items marked \u{D7} are put right."
            );
            report.extend(wrapped(&told, text));
        }
        let shown = Shown {
            head: release_lines(&release, text),
            report,
            notes: note_list(&release.notes, notes),
            url: page_of(&release.version.to_string()),
            update: met,
        };
        self.show_update_form(shown, met.then(|| Box::new(release)), focused);
    }

    /// The updater's window of `shown`; `release` the one Update installs.
    fn show_update_form(&mut self, shown: Shown, release: Option<Box<Release>>, focused: usize) {
        let screen = (self.layout.width, self.layout.height);
        let (mut form, buttons) = update_form::form(title(), &shown, screen);
        if focused != 0 {
            form.focus = buttons.close;
        }
        let action = FormAction::Update {
            release,
            url: shown.url,
            buttons,
        };
        self.show_dialog(Dialog::Form { form, action });
    }

    /// The updater's window closed by `button`: Update installs, "Open the page" opens the release's page
    /// in the browser and leaves the window up (U8k).
    pub(super) fn finish_update_form(
        &mut self,
        (release, url, buttons): (Option<Box<Release>>, String, update_form::Buttons),
        form: &super::form::Form,
        button: Option<usize>,
    ) {
        match button {
            Some(pressed) if Some(pressed) == buttons.update => {
                if let Some(release) = release {
                    self.update_to(*release);
                }
            }
            Some(pressed) if pressed == buttons.open => {
                update_form::open_page(&url);
                let action = FormAction::Update {
                    release,
                    url,
                    buttons,
                };
                let mut form = form.clone();
                form.focus = pressed;
                self.show_dialog(Dialog::Form { form, action });
            }
            _ => {}
        }
    }

    /// Update: `release` downloaded, checked, unpacked and put in place of the program's files.
    pub(super) fn update_to(&mut self, release: Release) {
        let program = match program_dir() {
            Ok(program) => program,
            Err(error) => return self.show_error(title(), &error),
        };
        let done = Arc::new(AtomicU64::new(0));
        let counted = Arc::clone(&done);
        let total = release.package.size;
        let lines = vec![
            msg!(UpdDownloading, "Downloading Nova Commander {0}\u{2026}")
                .fill(&[&release.version]),
            release.package.name.clone(),
        ];
        // Its end comes this way, not as the work's: Esc lets the window go, but files moving then end
        // as they end, and that is told.
        let (sender, outcome) = mpsc::channel();
        self.work.updated = Some(outcome);
        self.wait_for_stoppable(lines, move || {
            let stop = crate::vfs::stop::current();
            let updated = update::update_to(&release, &program, &counted, &|| {
                stop.load(Ordering::Relaxed)
            });
            let _ = sender.send((updated, release));
            Box::new(|app: &mut App| {
                app.tell_outcome();
            })
        });
        self.show_progress(done, total);
    }

    /// The update's end told, when it has come: true then.
    fn tell_outcome(&mut self) -> bool {
        let Some(outcome) = &self.work.updated else {
            return false;
        };
        match outcome.try_recv() {
            Ok((updated, release)) => {
                self.work.updated = None;
                self.tell_updated(updated, &release);
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.work.updated = None;
                false
            }
        }
    }

    /// How the update went told; done: Exit now / Later. Stopped: Esc's notice has said so.
    fn tell_updated(&mut self, updated: io::Result<()>, release: &Release) {
        match updated {
            Err(error) if crate::platform::net::is_stopped(&error) => {}
            Err(error) => {
                let text = msg!(
                    UpdFailed,
                    "Nova Commander {0} is not installed, the program is as it was: {1}"
                );
                self.show_update_error(&text.fill(&[&release.version, &error]));
            }
            Ok(()) => self.show_dialog(Dialog::Confirm {
                title: title().to_string(),
                lines: vec![
                    msg!(UpdInstalled, "Nova Commander {0} is installed.")
                        .fill(&[&release.version]),
                    msg!(UpdNextStart, "It runs from the program's next start on.").to_string(),
                ],
                buttons: vec![
                    msg!(UpdExitNow, "Exit now").text(),
                    msg!(UpdLater, "Later").text(),
                ],
                focused: 0,
                danger: false,
                action: ConfirmAction::UpdatedExit,
            }),
        }
    }
}

impl App {
    /// An updater's error told in lines that fit the dialog.
    fn show_update_error(&mut self, text: &str) {
        self.show_dialog(Dialog::error(title(), wrapped(text, WIDTH)));
    }
}

/// `text` wrapped to `width` after `mark` ("- ", "\u{221A} "), its next lines indented as far.
fn hanging(mark: &str, text: &str, width: usize) -> Vec<String> {
    let indent = " ".repeat(mark.chars().count());
    let width = width.saturating_sub(indent.len());
    (wrapped(text, width).into_iter().enumerate())
        .map(|(at, line)| match at {
            0 => format!("{mark}{line}"),
            _ => format!("{indent}{line}"),
        })
        .collect()
}

/// A notes' line as it reads in the dialog: markdown's marks dropped (`**`, `` ` ``, a heading's `#`s,
/// a quote's `>`), a list's item kept with its `- `, all wrapped to `width`.
fn note_lines(line: &str, width: usize) -> Vec<String> {
    let plain = link_texts(&line.replace("**", "").replace('`', ""));
    let plain = plain.trim_start_matches('#').trim_start_matches('>').trim();
    if let Some(number) = numbered(plain) {
        return hanging(&plain[..number], &plain[number..], width);
    }
    match plain
        .strip_prefix("- ")
        .or_else(|| plain.strip_prefix("* "))
    {
        Some(item) => hanging("- ", item, width),
        None => wrapped(plain, width),
    }
}

/// Notes' lines joined as markdown joins them: a paragraph or a list's item goes on over the lines
/// after it (indented or not) up to a blank line, an item, a heading or a quote.
fn paragraphs(notes: &str) -> Vec<String> {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut open = false;
    for line in notes.lines().map(str::trim) {
        if line.is_empty() {
            open = false;
            continue;
        }
        let starts = ["- ", "* ", "#", ">"]
            .iter()
            .any(|mark| line.starts_with(mark))
            || numbered(line).is_some();
        match paragraphs.last_mut() {
            Some(last) if open && !starts && !last.starts_with('#') => {
                last.push(' ');
                last.push_str(line);
            }
            _ => paragraphs.push(line.to_string()),
        }
        open = true;
    }
    paragraphs
}

/// Markdown's links as their texts: `[CHANGELOG.md](https://...)` -> `CHANGELOG.md`.
fn link_texts(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let linked = rest[open..].find("](").and_then(|middle| {
            let after = open + middle + 2;
            rest[after..]
                .find(')')
                .map(|end| (open + middle, after + end))
        });
        let Some((middle, end)) = linked else {
            break;
        };
        out.push_str(&rest[..open]);
        out.push_str(&rest[open + 1..middle]);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The length of an ordered list's mark at `line`'s start ("1. ", "12. "); none for other lines.
fn numbered(line: &str) -> Option<usize> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0 && line[digits..].starts_with(". ")).then_some(digits + 2)
}

/// A newer release told in lines of `width`: its version and this one's, the day it was released.
fn release_lines(release: &Release, width: usize) -> Vec<String> {
    let available = msg!(
        UpdAvailable,
        "Nova Commander {0} is available (this one is {1})."
    )
    .fill(&[&release.version, &update::this_version()]);
    let mut lines = wrapped(&available, width);
    lines.extend(released_on(release.published.as_deref()));
    lines
}

/// The page of the release of `version` (`0.1.0-alpha.13`) on GitHub.
fn page_of(version: &str) -> String {
    format!("{}/releases/tag/v{version}", update::WEB)
}

/// This version the newest, told with what the releases say of it (U8j, the owner: "the date it was
/// released and other useful information, even when installed"): its day, its notes, its page (all
/// the releases' when the releases do not list it), for a screen of `columns`.
fn newest_shown(this: Option<&update::release::Published>, columns: u16) -> Shown {
    let (width, notes) = update_form::text_widths(columns);
    let text = msg!(UpdNewest, "Nova Commander {0} is the newest version.")
        .fill(&[&update::this_version()]);
    let mut head = wrapped(&text, width);
    head.extend(this.and_then(|this| released_on(this.date.as_deref())));
    Shown {
        head,
        report: Vec::new(),
        notes: (this.map(|this| note_list(&this.notes, notes))).unwrap_or_default(),
        url: this.map_or_else(
            || format!("{}/releases", update::WEB),
            |this| page_of(&this.version.to_string()),
        ),
        update: false,
    }
}

/// "Released on 2026-12-04." when the day is told.
fn released_on(day: Option<&str>) -> Option<String> {
    day.map(|day| msg!(UpdReleasedOn, "Released on {0}.").fill(&[&day]))
}

/// The notes' lines as text of `width`, all of them (the window's list scrolls through them).
fn note_list(notes: &str, width: usize) -> Vec<String> {
    (paragraphs(notes).iter())
        .flat_map(|paragraph| note_lines(paragraph, width))
        .collect()
}

#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
