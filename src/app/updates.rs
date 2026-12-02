//! Options > "Check for updates" (ADR-0036): the program's releases read under a waiting window (Esc),
//! then "the newest version", or the new one told with its release's notes and Update / Cancel. Update
//! downloads its package under a window with the percent bar (Esc), checks, unpacks and puts it in place,
//! then tells the new version starts with the next start (Exit now / Later).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{SystemTime, UNIX_EPOCH};

use super::App;
use super::dialog::{ConfirmAction, Dialog};
use super::options_pages::Field;
use crate::lang::msg;
use crate::update::{self, Release};

/// How an update ended, sent by its work.
pub(super) type Outcome = mpsc::Receiver<(io::Result<()>, Release)>;

/// The most lines of a release's notes a window shows.
const NOTES: usize = 12;

/// The updater's windows' title.
fn title() -> &'static str {
    msg!(UpdTitle, "Updates").text()
}

#[cfg(not(test))]
fn releases() -> String {
    update::RELEASES.to_string()
}

#[cfg(not(test))]
fn program_dir() -> io::Result<PathBuf> {
    crate::settings::program_dir()
}

#[cfg(test)]
thread_local! {
    /// The releases' address this test's thread reads (its own server).
    pub(super) static TEST_RELEASES: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// The program's folder this test's thread updates (its own).
    pub(super) static TEST_PROGRAM: std::cell::RefCell<PathBuf> = const { std::cell::RefCell::new(PathBuf::new()) };
}

#[cfg(test)]
fn releases() -> String {
    let url = TEST_RELEASES.with(|url| url.borrow().clone());
    assert!(
        !url.is_empty(),
        "a test reads its own server, never {}",
        update::RELEASES
    );
    url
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
            let found = update::newest(&url, &update::this_version(), &|| {
                stop.load(Ordering::Relaxed)
            });
            Box::new(move |app: &mut App| app.tell_found(found))
        });
    }

    /// What the check found told.
    fn tell_found(&mut self, found: io::Result<Option<Release>>) {
        match found {
            Err(error) if crate::platform::net::is_stopped(&error) => self.show_stopped(),
            Err(error) => self.show_error(title(), &error),
            Ok(None) => {
                let text = msg!(UpdNewest, "Nova Commander {0} is the newest version.")
                    .fill(&[&update::this_version()]);
                self.show_dialog(Dialog::message(title(), vec![text]));
            }
            Ok(Some(release)) => self.offer_update(release, 0),
        }
    }

    /// A newer release told with Update / Cancel, the button `focused` focused.
    pub(super) fn offer_update(&mut self, release: Release, focused: usize) {
        self.show_dialog(Dialog::Confirm {
            title: title().to_string(),
            lines: release_lines(&release),
            buttons: vec![
                msg!(UpdUpdate, "Update").text(),
                msg!(Cancel, "Cancel").text(),
            ],
            focused,
            danger: false,
            action: ConfirmAction::Update(Box::new(release)),
        });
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
            Err(error) => self.show_error(title(), &error),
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

/// A newer release told: its version and this one's, then its notes' first lines.
fn release_lines(release: &Release) -> Vec<String> {
    let available = msg!(
        UpdAvailable,
        "Nova Commander {0} is available (this one is {1})."
    )
    .fill(&[&release.version, &update::this_version()]);
    let mut lines = vec![available];
    let notes: Vec<&str> = (release.notes.lines())
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect();
    if !notes.is_empty() {
        lines.push(String::new());
        lines.extend(notes.iter().take(NOTES).map(|line| line.to_string()));
        if notes.len() > NOTES {
            lines.push("\u{2026}".to_string());
        }
    }
    lines
}

#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
