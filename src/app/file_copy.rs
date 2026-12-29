//! A file of a plugin's panel copied to the disk behind the screen (U13a, ADR-0038 §12): for the plugins
//! that show a file their own way - the quick view's, a window's next picture. No window, no keys held:
//! whoever wants the copy looks at it at the program's ticks. Let go, its copying stops and what it
//! wrote goes.

use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::extracted::{extract_into, new_folder};
use crate::vfs::{self, VfsPath};

/// How far the copying is.
#[derive(Debug)]
enum Stage {
    Copying,
    /// The program's folder that holds the copy, and the copy.
    Done(PathBuf, PathBuf),
    Failed,
    /// Nobody wants it any more: what comes is deleted.
    LetGo,
}

/// What a look at the copy tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Copied {
    /// Still copied, for so long.
    Copying(Duration),
    Here(PathBuf),
    Failed,
}

/// One file's copy.
#[derive(Debug)]
pub struct FileCopy {
    origin: VfsPath,
    /// The program's folder the copy goes to, made first: known while it is copied, so that the
    /// program's end deletes it even when the copying has not ended yet.
    folder: Option<PathBuf>,
    stage: Arc<Mutex<Stage>>,
    stop: Arc<AtomicBool>,
    since: Instant,
}

fn locked(stage: &Mutex<Stage>) -> MutexGuard<'_, Stage> {
    stage.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FileCopy {
    /// `origin` copied from now on, on a thread of its own.
    pub fn start(origin: VfsPath) -> Self {
        let stage = Arc::new(Mutex::new(Stage::Copying));
        let stop = Arc::new(AtomicBool::new(false));
        let (from, told, stopped) = (origin.clone(), Arc::clone(&stage), Arc::clone(&stop));
        let folder = new_folder().ok();
        let made = folder.clone();
        let thread = std::thread::Builder::new().name("panel file copy".to_string());
        let spawned = thread.spawn(move || {
            let name = from.file_name().unwrap_or_default();
            let copied = vfs::stop::stopped_by(stopped, || {
                let made = made.ok_or_else(|| io::Error::other("no folder of the program's"))?;
                let reader =
                    vfs::provider_for(&from).and_then(|provider| provider.open_read(&from));
                match reader {
                    Ok(reader) => extract_into(reader, &name, made),
                    Err(error) => {
                        let _ = crate::platform::files::remove_own_folder(&made);
                        Err(error)
                    }
                }
            });
            let mut stage = locked(&told);
            match (copied, &*stage) {
                (Ok((folder, _)), Stage::LetGo) => {
                    let _ = crate::platform::files::remove_own_folder(&folder);
                }
                (Ok((folder, copy)), _) => *stage = Stage::Done(folder, copy),
                (Err(_), Stage::LetGo) => {}
                (Err(_), _) => *stage = Stage::Failed,
            }
        });
        if spawned.is_err() {
            *locked(&stage) = Stage::Failed;
        }
        Self {
            origin,
            folder,
            stage,
            stop,
            since: Instant::now(),
        }
    }

    /// How it stands.
    pub fn look(&self) -> Copied {
        match &*locked(&self.stage) {
            Stage::Copying => Copied::Copying(self.since.elapsed()),
            Stage::Done(_, copy) => Copied::Here(copy.clone()),
            Stage::Failed | Stage::LetGo => Copied::Failed,
        }
    }

    /// The program's folder that holds the copy, or will while it is copied.
    pub fn folder(&self) -> Option<PathBuf> {
        match &*locked(&self.stage) {
            Stage::Done(folder, _) => Some(folder.clone()),
            Stage::Copying => self.folder.clone(),
            Stage::Failed | Stage::LetGo => None,
        }
    }
}

impl Drop for FileCopy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let before = std::mem::replace(&mut *locked(&self.stage), Stage::LetGo);
        if let Stage::Done(folder, _) = before {
            // Whoever read the copy may hold it for a moment yet.
            super::panel::forget_copy(folder);
        }
    }
}

/// The most copies a window keeps: the ones asked for longest ago go first.
pub const MOST: usize = 16;

/// The copies a plugin's window asked for, the one asked for last at the end.
#[derive(Debug, Default)]
pub struct FileCopies {
    copies: VecDeque<FileCopy>,
}

impl FileCopies {
    /// The copy of `origin`, its copying started when it is not there. One that failed is told so once
    /// and let go: asked for again, it is tried again.
    pub fn ask(&mut self, origin: &VfsPath) -> Copied {
        let at = self.copies.iter().position(|copy| copy.origin == *origin);
        let copy = (at.and_then(|at| self.copies.remove(at)))
            .unwrap_or_else(|| FileCopy::start(origin.clone()));
        let stands = copy.look();
        if stands != Copied::Failed {
            self.copies.push_back(copy);
        }
        while self.copies.len() > MOST {
            self.copies.pop_front();
        }
        stands
    }

    /// The program's folders that hold them.
    pub fn folders(&self) -> impl Iterator<Item = PathBuf> {
        self.copies.iter().filter_map(FileCopy::folder)
    }
}

#[cfg(test)]
#[path = "file_copy_tests.rs"]
mod tests;
