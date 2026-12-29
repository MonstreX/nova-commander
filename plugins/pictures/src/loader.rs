//! A picture decoded on a thread of its own (ADR-0015: the window never waits for a file): loading,
//! decoded, or failed with the decoder's words; a decoder that panics is a failure too. At most
//! [`DECODERS`] decode at once; one no longer wanted (its state gone: the next picture asked meanwhile)
//! is not decoded when its turn comes (review I7: held PgDn started a decode per picture). U11c: a
//! picture may come in two steps - a RAW's embedded preview at once, its full picture after it - the
//! slow second steps taking turns of their own, so they never hold up the next picture's first. The
//! threads are remembered for the plugin's end ([`end`]): none may outlive its library.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;

use crate::decode::{Picture, decode_in_steps};

/// How many pictures decode at once (the one shown and the one ahead).
pub const DECODERS: usize = 2;

/// How many full pictures after their previews decode at once (U11c: Windows' RAW codec takes most of
/// a second, one at a time keeps the processor for the previews).
pub const FINISHERS: usize = 1;

/// Decodes running, at most `most`, and the wait for one to end.
pub struct Pool {
    running: Mutex<usize>,
    ended: Condvar,
    most: usize,
}

impl Pool {
    const fn new(most: usize) -> Self {
        Self {
            running: Mutex::new(0),
            ended: Condvar::new(),
            most,
        }
    }
}

static FIRST_STEPS: Pool = Pool::new(DECODERS);
static SECOND_STEPS: Pool = Pool::new(FINISHERS);

/// The decodes' threads not waited for yet.
static THREADS: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

/// The threads that ended waited for to their last instruction, the rest left in `threads`.
fn reap(threads: &mut Vec<JoinHandle<()>>) {
    for ended in threads.extract_if(.., |thread| thread.is_finished()) {
        // A decoder's panic is told by its picture already (`Failed`).
        let _ = ended.join();
    }
}

/// The plugin's end, its library let go after it: with a picture still decoding the library stays loaded
/// until the program ends (a decode may take seconds: nobody waits for it), and where the system refuses
/// that the decodes are waited for.
pub fn end() {
    let mut threads = THREADS.lock().unwrap_or_else(PoisonError::into_inner);
    reap(&mut threads);
    if !threads.is_empty() && !nc_plugin_sdk::system::keep_library_loaded() {
        for thread in threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// A decode's turn in a [`Pool`]: taken when there is room, given back when dropped.
struct Turn(&'static Pool);

impl Turn {
    fn take(pool: &'static Pool) -> Self {
        let mut running = pool
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while *running >= pool.most {
            running = pool
                .ended
                .wait(running)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        *running += 1;
        Self(pool)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut running = self
            .0
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *running = running.saturating_sub(1);
        self.0.ended.notify_one();
    }
}

/// A decoder's step: the picture or the failure, and whether it is the last.
pub(crate) type Step = (Result<Picture, String>, bool);

/// A decode on its way: its result to come, and whether it is still wanted.
#[derive(Debug)]
pub struct Pending {
    receiver: Receiver<Step>,
    wanted: Arc<AtomicBool>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.wanted.store(false, Ordering::Relaxed);
    }
}

/// A picture's state.
#[derive(Debug)]
pub enum State {
    /// Decoding since the time given.
    Loading(Pending, Instant),
    Ready(Picture),
    /// U11c: a first picture shown (a RAW's preview) while the full one decodes.
    Rough(Picture, Pending),
    Failed(String),
}

impl State {
    /// Page `page` of the picture at `path` decoding.
    pub fn start(path: PathBuf, page: usize) -> Self {
        let (sender, receiver) = mpsc::channel();
        let wanted = Arc::new(AtomicBool::new(true));
        let still = Arc::clone(&wanted);
        let decoding = std::thread::spawn(move || {
            let mut turn = Some(Turn::take(&FIRST_STEPS));
            if !still.load(Ordering::Relaxed) {
                return;
            }
            let mut onward = || {
                turn = None;
                turn = Some(Turn::take(&SECOND_STEPS));
                still.load(Ordering::Relaxed)
            };
            decode_in_steps(&path, page, &mut onward, &mut |step, last| {
                let _ = sender.send((step, last));
            });
        });
        let mut threads = THREADS.lock().unwrap_or_else(PoisonError::into_inner);
        reap(&mut threads);
        threads.push(decoding);
        drop(threads);
        Self::Loading(Pending { receiver, wanted }, Instant::now())
    }

    /// The decoder's next step taken if it came; whether the state changed. A second step that never
    /// comes (none finer, or its decoder failed) leaves the first.
    pub fn poll(&mut self) -> bool {
        let (Self::Loading(pending, _) | Self::Rough(_, pending)) = self else {
            return false;
        };
        let step = match pending.receiver.try_recv() {
            Ok(step) => Some(step),
            Err(TryRecvError::Disconnected) => None,
            Err(TryRecvError::Empty) => return false,
        };
        let old = std::mem::replace(self, Self::Failed(String::new()));
        *self = match (old, step) {
            (Self::Loading(pending, _), Some((Ok(picture), false))) => {
                Self::Rough(picture, pending)
            }
            (Self::Loading(..) | Self::Rough(..), Some((Ok(picture), true))) => {
                Self::Ready(picture)
            }
            (Self::Loading(..), Some((Err(error), _))) => Self::Failed(error),
            (Self::Loading(..), None) => Self::Failed("The decoder failed".to_string()),
            (Self::Rough(picture, _), _) => Self::Ready(picture),
            (other, _) => other,
        };
        true
    }

    /// The picture, decoded (or its first step).
    pub fn picture(&self) -> Option<&Picture> {
        match self {
            Self::Ready(picture) | Self::Rough(picture, _) => Some(picture),
            _ => None,
        }
    }

    /// A state the tests feed by hand: its sender and the state loading.
    #[cfg(test)]
    pub(crate) fn fed() -> (mpsc::Sender<Step>, Self) {
        let (sender, receiver) = mpsc::channel();
        let wanted = Arc::new(AtomicBool::new(true));
        let state = Self::Loading(Pending { receiver, wanted }, Instant::now());
        (sender, state)
    }

    /// Waits until the decoder ends (the tests').
    #[cfg(test)]
    pub fn wait(&mut self) {
        while matches!(self, Self::Loading(..) | Self::Rough(..)) {
            if !self.poll() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }
}

#[cfg(test)]
#[path = "loader_tests.rs"]
mod tests;
