//! FAR's "Access denied" over a folder a panel may not read (`enum_files::get` through its elevation,
//! `create_file`'s "to open this object:"): asked by the panel's reading on its own thread, answered on
//! the screen's, over what is in front, which comes back after. Ok reads it through the helper; Skip or
//! Esc leaves the reading's own error.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::app::dialog::{Dialog, FormAction};
use crate::app::form::Form;
use crate::app::{App, Overlay};
use crate::jobs::elevation::Verb;
use crate::vfs::VfsPath;
use crate::vfs::local::elevated_session;

/// How often a reading waiting for its answer looks whether it is still wanted.
const CANCEL_POLL: Duration = Duration::from_millis(100);

/// Where an answer goes, and whether the reading still waits for it.
struct Reply {
    sender: Sender<Option<bool>>,
    waiting: Arc<AtomicBool>,
}

/// One question: the folder and where its answer goes.
struct Asked {
    folder: PathBuf,
    reply: Reply,
}

/// The questions waiting for the screen, the one shown and what it stands over.
pub struct ReadQuestions {
    sender: Sender<Asked>,
    asked: Receiver<Asked>,
    answering: Option<Reply>,
    behind: Option<Overlay>,
}

impl Default for ReadQuestions {
    fn default() -> Self {
        let (sender, asked) = channel();
        Self {
            sender,
            asked,
            answering: None,
            behind: None,
        }
    }
}

impl ReadQuestions {
    /// What a reading asks with (on its thread): the folder sent to the screen's thread, the answer
    /// waited for while the reading is wanted; none when the program has stopped listening.
    fn asker(&self) -> Arc<elevated_session::ReadAsker> {
        let sender = Mutex::new(self.sender.clone());
        Arc::new(move |folder: &Path, cancel: &AtomicBool| {
            let (reply, answer) = channel();
            let waiting = Arc::new(AtomicBool::new(true));
            let asked = Asked {
                folder: folder.to_path_buf(),
                reply: Reply {
                    sender: reply,
                    waiting: Arc::clone(&waiting),
                },
            };
            (sender.lock().unwrap_or_else(PoisonError::into_inner))
                .send(asked)
                .ok()?;
            let answer = loop {
                match answer.recv_timeout(CANCEL_POLL) {
                    Ok(answer) => break answer,
                    Err(RecvTimeoutError::Disconnected) => break None,
                    Err(RecvTimeoutError::Timeout) if cancel.load(Ordering::Relaxed) => {
                        break None;
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
            };
            waiting.store(false, Ordering::Relaxed);
            answer
        })
    }
}

impl App {
    /// The panels' readings ask from now on (main's start; tests never start the helper).
    pub fn listen_for_read_questions(&self) {
        elevated_session::set_read_asker(self.work.reads.asker());
    }

    /// The question itself in front, no help over it.
    fn question_on_top(&self) -> bool {
        matches!(
            self.overlay,
            Some(Overlay::Dialog(Dialog::Form {
                action: FormAction::ReadElevated,
                ..
            }))
        )
    }

    fn read_question_in_front(&self) -> bool {
        self.work.reads.answering.is_some()
            && matches!(
                self.behind_help(),
                Some(Overlay::Dialog(Dialog::Form {
                    action: FormAction::ReadElevated,
                    ..
                }))
            )
    }

    /// A question of a reading shown once none is: over what is in front. One whose dialog another
    /// window took the place of is answered as Esc; one whose reading no longer waits (another took
    /// its place, the panel went elsewhere) goes from the screen.
    pub(in crate::app) fn pump_read_question(&mut self) -> bool {
        let mut changed = false;
        if let Some(reply) = &self.work.reads.answering {
            let waiting = reply.waiting.load(Ordering::Relaxed);
            if waiting && self.read_question_in_front() {
                return false;
            }
            if !waiting && self.question_on_top() {
                self.overlay = self.work.reads.behind.take();
                changed = true;
            }
            if let Some(reply) = self.work.reads.answering.take() {
                let _ = reply.sender.send(None);
            }
            self.work.reads.behind = None;
        }
        let Ok(asked) = self.work.reads.asked.try_recv() else {
            return changed;
        };
        self.work.reads.behind = self.overlay.take();
        self.work.reads.answering = Some(asked.reply);
        self.show_dialog(Dialog::Form {
            form: super::form(&VfsPath::local(&asked.folder), Verb::Open),
            action: FormAction::ReadElevated,
        });
        true
    }

    /// Ok: read through the helper; Skip: not; Esc: neither. "Do not ask again" kept for the session,
    /// "Do this for all current objects" until the next key or click on the panels (FAR's
    /// `ElevationApproveDlgSync`: Esc with it ticked is a no for now as well).
    pub(in crate::app) fn finish_read_question(&mut self, form: &Form, button: Option<usize>) {
        super::keep_for_the_session(form, button);
        let answer = match button {
            Some(super::OK) => Some(true),
            Some(super::SKIP) => Some(false),
            _ => None,
        };
        if form.is_checked(super::FOR_ALL) {
            elevated_session::keep_read_answer(answer == Some(true));
        }
        if let Some(reply) = self.work.reads.answering.take() {
            let _ = reply.sender.send(answer);
        }
        if self.overlay.is_none() {
            self.overlay = self.work.reads.behind.take();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fileops::tests::app_in;

    #[test]
    fn a_readings_question_is_shown_and_its_answer_goes_back() {
        let temp = tempfile::tempdir().unwrap();
        let mut app = app_in(temp.path());
        let asker = app.work.reads.asker();
        let folder = temp.path().join("denied");
        let asking = std::thread::spawn({
            let folder = folder.clone();
            move || asker(&folder, &AtomicBool::new(false))
        });
        while !app.pump_read_question() {
            std::thread::sleep(Duration::from_millis(5));
        }
        let Some(Overlay::Dialog(Dialog::Form { form, action })) = app.overlay.take() else {
            panic!("no question");
        };
        assert_eq!(action, FormAction::ReadElevated);
        assert!(super::super::is_it(&form));
        let shown = format!("{form:?}");
        assert!(shown.contains("to open this object:"), "{shown}");
        assert!(shown.contains("denied"), "{shown}");

        app.finish_read_question(&form, Some(super::super::OK));

        assert_eq!(asking.join().unwrap(), Some(true));
        assert!(app.work.reads.answering.is_none());
        // "Do this for all current objects", on by default: the panel's next readings are not asked.
        let unasked = AtomicBool::new(false);
        assert!(elevated_session::may_read(&folder, &unasked));
        elevated_session::forget_read_answer();
        assert!(
            !elevated_session::may_read(&folder, &unasked),
            "asked again"
        );
    }

    #[test]
    fn a_question_its_reading_no_longer_waits_for_goes_from_the_screen() {
        let temp = tempfile::tempdir().unwrap();
        let mut app = app_in(temp.path());
        let asker = app.work.reads.asker();
        let cancel = Arc::new(AtomicBool::new(false));
        let asking = std::thread::spawn({
            let (folder, cancel) = (temp.path().join("denied"), Arc::clone(&cancel));
            move || asker(&folder, &cancel)
        });
        while !app.pump_read_question() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.question_on_top());
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(asking.join().unwrap(), None);

        assert!(app.pump_read_question(), "the screen changed");
        assert!(app.overlay.is_none(), "what stood behind it: nothing");
        assert!(app.work.reads.answering.is_none());
    }

    #[test]
    fn a_reading_no_longer_wanted_stops_waiting_for_its_answer() {
        let temp = tempfile::tempdir().unwrap();
        let app = app_in(temp.path());
        let asker = app.work.reads.asker();
        let cancel = AtomicBool::new(true);
        assert_eq!(asker(temp.path(), &cancel), None);
    }
}
