//! Files summed one after another under the progress window (Integrity Checker's `RunGeneration`): Esc
//! asks "Abort calculations?" when the settings say so (No goes on); a file that cannot be read asks
//! Skip / Skip all / Retry / Cancel (Esc skips it, as there).

use std::path::Path;

use nc_plugin_sdk::{Host, Message, msg};

use crate::algorithm::{Algorithm, Failed, file_sum};
use crate::progress::Progress;

/// The progress window's title.
pub fn processing() -> &'static str {
    msg!(Processing, "Processing").text()
}

/// A run of sums.
pub struct Runner<'a> {
    host: &'a Host,
    confirm_abort: bool,
    pub progress: Progress,
    /// "Skip all" was chosen: the next files that cannot be read are skipped unasked.
    skip_all: bool,
    /// The user stopped the run.
    pub aborted: bool,
}

/// What the error's question answered.
enum Answer {
    Skip,
    SkipAll,
    Retry,
    Cancel,
}

impl<'a> Runner<'a> {
    pub fn new(host: &'a Host, confirm_abort: bool, progress: Progress) -> Self {
        Self {
            host,
            confirm_abort,
            progress,
            skip_all: false,
            aborted: false,
        }
    }

    /// The sum of the file `path` (shown as `shown`, `size` bytes, the `index`th of the run), in upper
    /// case when `upper`; none when it was skipped or the run stopped ([`Runner::aborted`]).
    pub fn sum(
        &mut self,
        (path, shown, size): (&Path, &str, u64),
        index: usize,
        algorithm: Algorithm,
        upper: bool,
    ) -> Option<String> {
        self.progress.algorithm = algorithm.name();
        self.progress.next_file(index, shown, size);
        loop {
            self.progress.restart_file();
            let failed = match file_sum(path, algorithm, &mut |read| self.block(read)) {
                Ok(sum) if upper => return Some(sum.to_ascii_uppercase()),
                Ok(sum) => return Some(sum),
                Err(failed) => failed,
            };
            if let Failed::Stopped = failed {
                self.aborted = true;
                return None;
            }
            match self.error(shown) {
                Answer::Retry => {}
                Answer::Skip => return None,
                Answer::SkipAll => {
                    self.skip_all = true;
                    return None;
                }
                Answer::Cancel => {
                    self.aborted = true;
                    return None;
                }
            }
        }
    }

    /// A block read: false to stop (Esc, confirmed); the window drawn when due.
    fn block(&mut self, read: u64) -> bool {
        if self.host.cancelled() {
            if !self.confirm_abort || ask_abort(self.host) {
                return false;
            }
            self.host.resume();
        }
        if self.progress.read(read) {
            let lines = self.progress.lines();
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            self.host.busy(processing(), &lines);
        }
        true
    }

    /// The question about a file that cannot be read (`DisplayHashGenerateError`).
    fn error(&self, shown: &str) -> Answer {
        if self.skip_all {
            return Answer::Skip;
        }
        let message = Message::new(
            error_title(),
            &[
                msg!(CannotCalculate, "Can not calculate hash for").text(),
                shown,
            ],
        )
        .warning()
        .buttons(&[
            msg!(Skip, "Skip").text(),
            msg!(SkipAll, "Skip All").text(),
            msg!(Retry, "Retry").text(),
            msg!(Cancel, "Cancel").text(),
        ]);
        match self.host.show(&message) {
            Some(1) => Answer::SkipAll,
            Some(2) => Answer::Retry,
            Some(3) => Answer::Cancel,
            _ => Answer::Skip,
        }
    }
}

/// "Error".
pub fn error_title() -> &'static str {
    msg!(Error, "Error").text()
}

/// "Abort calculations?": true for Yes.
fn ask_abort(host: &Host) -> bool {
    let message = Message::new(
        msg!(Confirm, "Confirm").text(),
        &[msg!(AskAbort, "Abort calculations?").text()],
    )
    .warning()
    .buttons(&[msg!(Yes, "Yes").text(), msg!(No, "No").text()]);
    host.show(&message) == Some(0)
}

/// A message with an OK button, a warning when `warning`.
pub fn tell(host: &Host, title: &str, lines: &[&str], warning: bool) {
    let message = Message::new(title, lines).buttons(&[msg!(Ok, "OK").text()]);
    let message = if warning { message.warning() } else { message };
    let _ = host.show(&message);
}
