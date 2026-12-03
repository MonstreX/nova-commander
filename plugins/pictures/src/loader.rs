//! A picture decoded on a thread of its own (ADR-0015: the window never waits for a file): loading,
//! decoded, or failed with the decoder's words; a decoder that panics is a failure too. At most
//! [`DECODERS`] decode at once; one no longer wanted (its state gone: the next picture asked meanwhile)
//! is not decoded when its turn comes (review I7: held PgDn started a decode per picture).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use crate::decode::{Picture, decode};

/// How many pictures decode at once (the one shown and the one ahead).
pub const DECODERS: usize = 2;

/// The decoders running, and the wait for one to end.
static RUNNING: Mutex<usize> = Mutex::new(0);
static ENDED: Condvar = Condvar::new();

/// A decode's turn among the [`DECODERS`]: taken when there is room, given back when dropped.
struct Turn;

impl Turn {
    fn take() -> Self {
        let mut running = RUNNING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while *running >= DECODERS {
            running = ENDED
                .wait(running)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        *running += 1;
        Self
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut running = RUNNING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *running = running.saturating_sub(1);
        ENDED.notify_one();
    }
}

/// A decode on its way: its result to come, and whether it is still wanted.
#[derive(Debug)]
pub struct Pending {
    receiver: Receiver<Result<Picture, String>>,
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
    Failed(String),
}

impl State {
    /// Page `page` of the picture at `path` decoding.
    pub fn start(path: PathBuf, page: usize) -> Self {
        let (sender, receiver) = mpsc::channel();
        let wanted = Arc::new(AtomicBool::new(true));
        let still = Arc::clone(&wanted);
        std::thread::spawn(move || {
            let _turn = Turn::take();
            if still.load(Ordering::Relaxed) {
                let _ = sender.send(decode(&path, page));
            }
        });
        Self::Loading(Pending { receiver, wanted }, Instant::now())
    }

    /// The decoder's result taken if it came; whether the state changed.
    pub fn poll(&mut self) -> bool {
        let Self::Loading(pending, _) = self else {
            return false;
        };
        *self = match pending.receiver.try_recv() {
            Ok(Ok(picture)) => Self::Ready(picture),
            Ok(Err(error)) => Self::Failed(error),
            Err(TryRecvError::Disconnected) => Self::Failed("The decoder failed".to_string()),
            Err(TryRecvError::Empty) => return false,
        };
        true
    }

    /// The picture, decoded.
    pub fn picture(&self) -> Option<&Picture> {
        match self {
            Self::Ready(picture) => Some(picture),
            _ => None,
        }
    }

    /// Waits until the decoder ends (the tests').
    #[cfg(test)]
    pub fn wait(&mut self) {
        while matches!(self, Self::Loading(..)) {
            if !self.poll() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }
}

#[cfg(test)]
#[path = "loader_tests.rs"]
mod tests;
