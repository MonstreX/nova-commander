//! Reading a folder on a worker thread (ADR-0013 §5): a panel asks for a folder and gets a handle; the
//! entries come back through it. Dropping the handle stops a reading nobody waits for any more; stopping
//! it on purpose (Esc) keeps what was read, as FAR does. The folder read is also watched for changes
//! from then on (3b step 2), the watch opened here since opening it may take as long as reading.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use crate::jobs::disk_threads;
use crate::vfs::{self, Capabilities, Entry, PanelLook, VfsPath, Watch};

/// A folder being read.
pub struct Listing {
    dir: VfsPath,
    /// Its thread: a call hanging on a disk broken once nobody waits for it (ADR-0019 §4).
    thread: Option<thread::JoinHandle<()>>,
    /// Counts its thread as left on its disk once this is dropped before the thread ends (review R25).
    waited: Option<disk_threads::Waited>,
    result: Receiver<io::Result<Listed>>,
    read: Arc<AtomicUsize>,
    cancel: Arc<AtomicBool>,
}

/// A folder read.
#[derive(Debug)]
pub struct Listed {
    /// The folder requested, or the nearest existing one above it (`Request::refresh`).
    pub dir: VfsPath,
    pub entries: Vec<Entry>,
    /// Changes of `dir` from before it was read on; `None` when its provider reports none, or it is on
    /// a network drive and `Request::watch_remote` is off.
    pub watch: Option<Box<dyn Watch>>,
    /// What `dir` allows (ADR-0013 §4), asked here so the panel knows it before a key acts.
    pub capabilities: Capabilities,
    /// The provider's title and modes for `dir` (a plugin's panel).
    pub look: PanelLook,
    /// The free space shown with the folder, when `Request::free_space` asked for it (FAR's
    /// `FreeDiskSize`, read with the folder): see [`free_space`].
    pub free: Option<u64>,
}

/// How a folder is read.
#[derive(Debug, Clone, Default)]
pub struct Request {
    /// The panel's own folder read again: one that is gone gives the nearest existing folder above it,
    /// as FAR's `SetCurPath` does.
    pub refresh: bool,
    /// FAR's "Network drives autorefresh": folders on network drives are watched too.
    pub watch_remote: bool,
    /// A share's root (`\\server\share`) has a ".." too (FAR's with its Network plugin there).
    pub share_parent: bool,
    /// Every disk's root has a ".." (FAR's `ShowDotsInRoot`, Panel settings).
    pub dots_in_root: bool,
    /// The disk's free space is read too (FAR's `ShowPanelFree`).
    pub free_space: bool,
    /// The folder on a disk a plugin's panel stands for (FAR's `m_CurDir`): its disk's free space is
    /// that of a plugin's panel with real names.
    pub disk_folder: Option<std::path::PathBuf>,
}

/// Starts reading `dir`; a ".." entry comes first unless `dir` is a root (a plugin's root has one).
pub fn start(dir: VfsPath, request: Request) -> Listing {
    let (sender, result) = mpsc::channel();
    let read = Arc::new(AtomicUsize::new(0));
    let cancel = Arc::new(AtomicBool::new(false));
    // A disk with readings left hanging on it gets no more (review R25).
    let (slot, waited) = match disk_threads::take(&dir) {
        Ok(taken) => taken,
        Err(error) => {
            let _ = sender.send(Err(error));
            return Listing {
                dir,
                thread: None,
                waited: None,
                result,
                read,
                cancel,
            };
        }
    };
    let worker = {
        let (dir, read, cancel, sender) =
            (dir.clone(), read.clone(), cancel.clone(), sender.clone());
        move || {
            let _slot = slot;
            // The panel may be gone; then nobody wants the result.
            let _ = sender.send(read_existing(dir, request, &read, &cancel));
        }
    };
    let thread = match thread::Builder::new()
        .name("listing".to_string())
        .spawn(worker)
    {
        Ok(thread) => Some(thread),
        Err(error) => {
            let _ = sender.send(Err(error));
            None
        }
    };
    Listing {
        dir,
        thread,
        waited: Some(waited),
        result,
        read,
        cancel,
    }
}

impl Listing {
    pub fn dir(&self) -> &VfsPath {
        &self.dir
    }

    /// Entries read so far (FAR's "Reading: N files").
    pub fn read_so_far(&self) -> usize {
        self.read.load(Ordering::Relaxed)
    }

    /// The result, if it comes within `timeout`. Taken once: the handle is done with afterwards.
    pub fn wait(&self, timeout: Duration) -> Option<io::Result<Listed>> {
        match self.result.recv_timeout(timeout) {
            Ok(result) => Some(result),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Err(io::Error::other(
                "the folder reading stopped unexpectedly",
            ))),
        }
    }

    /// Esc: stop reading; the result then holds what was read.
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for Listing {
    /// Nobody waits for the reading any more: it stops, and a call it hangs in on a disk that does not
    /// answer is broken, its thread freed (review R25).
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = &self.thread {
            crate::platform::process::break_thread_io(thread);
        }
        // Nobody waits for it any more: its thread, if still on its disk, is counted as left there.
        let _ = self.waited.take();
    }
}

/// Reads `dir`, or the nearest existing folder above it for a refresh, watching what it reads.
fn read_existing(
    mut dir: VfsPath,
    request: Request,
    read: &AtomicUsize,
    cancel: &AtomicBool,
) -> io::Result<Listed> {
    loop {
        let watch = start_watch(&dir, &request);
        match read_all(&dir, &request, read, cancel) {
            Ok(entries) => {
                let provider = vfs::provider_for(&dir).ok();
                let capabilities = (provider.as_ref())
                    .map(|provider| provider.capabilities(&dir))
                    .unwrap_or_default();
                let look =
                    (provider.map(|provider| provider.look(&dir, cancel))).unwrap_or_default();
                let disk = crate::platform::volumes::free_space;
                let free = free_space(&dir, &request, &entries, &look, disk);
                return Ok(Listed {
                    dir,
                    entries,
                    watch,
                    capabilities,
                    look,
                    free,
                });
            }
            Err(error) if request.refresh && error.kind() == io::ErrorKind::NotFound => {
                match dir.parent() {
                    Some(parent) => dir = parent,
                    None => return Err(error),
                }
            }
            Err(error) => return Err(error),
        }
    }
}

/// FAR's `FreeDiskSize` while the panel shows it (`ShowPanelFree`): a disk folder's disk's; on a
/// plugin's panel with real names (`OPIF_REALNAMES`) that of the disk folder it stands for (`m_CurDir`),
/// else what its plugin tells (`OPIF_USEFREESIZE`). `None` where it is not known. `disk`: a disk
/// folder's free space.
fn free_space(
    dir: &VfsPath,
    request: &Request,
    entries: &[Entry],
    look: &PanelLook,
    disk: impl Fn(&std::path::Path) -> Option<u64>,
) -> Option<u64> {
    if !request.free_space {
        return None;
    }
    if let Some(path) = dir.as_local() {
        return disk(path);
    }
    if real_names(look, entries) {
        return request.disk_folder.as_deref().and_then(disk);
    }
    look.free
}

/// Whether a provider's panel is of files on a disk (FAR's `OPIF_REALNAMES`): it says so, empty as it
/// may be, or its first entry besides ".." has a real path.
pub fn real_names(look: &PanelLook, entries: &[Entry]) -> bool {
    let first = entries.iter().find(|entry| !entry.is_parent);
    look.real_names || first.is_some_and(|entry| entry.real_path.is_some())
}

fn start_watch(dir: &VfsPath, request: &Request) -> Option<Box<dyn Watch>> {
    if !request.watch_remote && dir.as_local().is_some_and(vfs::local::is_remote) {
        return None;
    }
    vfs::provider_for(dir).ok()?.watch(dir).ok()
}

/// Whether `dir`'s list starts with `..`: a folder with one above; a plugin's root too, leading back to
/// where the panel came from (FAR's plugin panels); a share's root while a plugin goes up from it
/// (`app::plugins::share_up`); a disk's root with FAR's `ShowDotsInRoot`.
fn has_parent_entry(dir: &VfsPath, leads_back: bool, request: &Request) -> bool {
    let share_root =
        || request.share_parent && dir.as_local().and_then(vfs::local::share_of).is_some();
    let disk_root = || request.dots_in_root && dir.as_local().is_some();
    dir.parent().is_some() || leads_back || share_root() || disk_root()
}

fn read_all(
    dir: &VfsPath,
    request: &Request,
    read: &AtomicUsize,
    cancel: &AtomicBool,
) -> io::Result<Vec<Entry>> {
    let provider = vfs::provider_for(dir)?;
    let mut entries = Vec::new();
    if has_parent_entry(dir, provider.leads_back(), request) {
        entries.push(Entry::parent());
    }
    let mut found = |entry| {
        entries.push(entry);
        read.fetch_add(1, Ordering::Relaxed);
    };
    let listed = match (provider.list(dir, cancel, &mut found), dir.as_local()) {
        // Nothing read for want of rights: the real path, FAR's question, then the elevated helper.
        (Err(denied), Some(path))
            if denied.kind() == io::ErrorKind::PermissionDenied
                && read.load(Ordering::Relaxed) == 0 =>
        {
            vfs::local::read_denied(path, cancel, &mut found, denied)
        }
        (listed, _) => listed,
    };
    match listed {
        Ok(()) => Ok(entries),
        Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(entries),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const LONG: Duration = Duration::from_secs(10);

    fn names(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.name.as_str()).collect()
    }

    #[test]
    fn a_folder_is_read_with_its_parent_entry_first() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("a.txt"), b"hello").unwrap();
        let listing = start(VfsPath::local(temp.path()), Request::default());
        let entries = listing.wait(LONG).unwrap().unwrap().entries;
        assert_eq!(names(&entries), vec!["..", "a.txt"]);
        assert!(entries[0].is_parent);
        assert_eq!(listing.read_so_far(), 1);
    }

    #[test]
    fn a_disk_root_has_a_parent_entry_and_the_free_space_only_when_asked() {
        let temp = tempfile::tempdir().unwrap();
        // The review of U18: the root is looked at as a path, never read (no real user paths).
        let root = VfsPath::local(temp.path().ancestors().last().unwrap());
        assert!(
            !has_parent_entry(&root, false, &Request::default()),
            "FAR's default: no \"..\" in a root"
        );
        let asked = Request {
            dots_in_root: true,
            free_space: true,
            ..Request::default()
        };
        assert!(
            has_parent_entry(&root, false, &asked),
            "FAR's ShowDotsInRoot"
        );
        let plain = start(VfsPath::local(temp.path()), Request::default())
            .wait(LONG)
            .unwrap()
            .unwrap();
        assert_eq!(plain.free, None, "not read unless shown");
        let inside = start(VfsPath::local(temp.path()), asked.clone())
            .wait(LONG)
            .unwrap()
            .unwrap();
        assert!(inside.free.is_some(), "FAR's FreeDiskSize");
        assert_eq!(names(&inside.entries), vec![".."], "one parent, not two");
    }

    /// A request showing the free space, `folder` the disk folder a plugin's panel stands for.
    fn showing(folder: &std::path::Path) -> Request {
        Request {
            free_space: true,
            disk_folder: Some(folder.to_path_buf()),
            ..Request::default()
        }
    }

    /// An entry with a real path in `folder`, and one without.
    fn entries(folder: &std::path::Path) -> (Entry, Entry) {
        let real = Entry {
            name: "a.txt".to_string(),
            real_path: Some(folder.join("a.txt")),
            ..Entry::default()
        };
        let plain = Entry {
            name: "b.txt".to_string(),
            ..Entry::default()
        };
        (real, plain)
    }

    /// A plugin's panel that tells 5 000 bytes free.
    fn telling() -> PanelLook {
        PanelLook {
            free: Some(5_000),
            ..PanelLook::default()
        }
    }

    /// `free_space` of a plugin's panel, the disk folder the request names 7 000 bytes free (the
    /// platform's answer played: a real disk's changes between two readings).
    fn plugin_free(request: &Request, entries: &[Entry], look: &PanelLook) -> Option<u64> {
        let plugin = VfsPath::parse("plugin://free/");
        let folder = request.disk_folder.clone();
        let disk = |path: &std::path::Path| (Some(path) == folder.as_deref()).then_some(7_000);
        free_space(&plugin, request, entries, look, disk)
    }

    #[test]
    fn a_plugins_panel_shows_its_disks_free_space_with_real_names_else_what_it_tells() {
        let temp = tempfile::tempdir().unwrap();
        let shown = showing(temp.path());
        let (real, plain) = entries(temp.path());
        let told = telling();
        let disk = |path: &std::path::Path| (path == temp.path()).then_some(7_000);
        assert_eq!(
            free_space(&VfsPath::local(temp.path()), &shown, &[], &told, disk),
            Some(7_000),
            "a disk folder: its disk's"
        );
        let on_disk = [Entry::parent(), real];
        assert_eq!(
            plugin_free(&shown, &on_disk, &told),
            Some(7_000),
            "FAR's OPIF_REALNAMES: m_CurDir's disk, before the plugin's own"
        );
        let own = [Entry::parent(), plain];
        assert_eq!(
            plugin_free(&shown, &own, &told),
            Some(5_000),
            "FAR's OPIF_USEFREESIZE"
        );
        assert_eq!(plugin_free(&shown, &own, &PanelLook::default()), None);
        let nowhere = Request {
            disk_folder: None,
            ..shown.clone()
        };
        // Every disk answering: none is asked but the request's folder (not the real paths' own).
        let plugin = VfsPath::parse("plugin://free/");
        let every = |_: &std::path::Path| Some(7_000);
        assert_eq!(
            free_space(&plugin, &nowhere, &on_disk, &told, every),
            None,
            "real names with no disk folder: not known"
        );
        let off = Request {
            free_space: false,
            ..shown
        };
        assert_eq!(plugin_free(&off, &own, &told), None, "not shown");
        assert_eq!(
            plugin_free(&off, &on_disk, &told),
            None,
            "not read unless shown"
        );
    }

    #[test]
    fn an_empty_plugins_panel_that_says_it_has_real_names_shows_its_disks_free_space() {
        let temp = tempfile::tempdir().unwrap();
        let shown = showing(temp.path());
        let told = telling();
        let empty = [Entry::parent()];
        let said = PanelLook {
            real_names: true,
            ..told.clone()
        };
        assert_eq!(
            plugin_free(&shown, &empty, &said),
            Some(7_000),
            "FAR's empty TmpPanel: OPIF_REALNAMES, the disk's"
        );
        assert_eq!(
            plugin_free(&shown, &empty, &told),
            Some(5_000),
            "empty without it: the plugin's own"
        );
    }

    #[test]
    fn a_panel_has_real_names_when_its_plugin_says_so_or_its_first_entry_has_one() {
        let temp = tempfile::tempdir().unwrap();
        let (real, plain) = entries(temp.path());
        let unknown = PanelLook::default();
        let said = PanelLook {
            real_names: true,
            ..PanelLook::default()
        };
        let empty = [Entry::parent()];
        assert!(real_names(
            &unknown,
            &[Entry::parent(), real, plain.clone()]
        ));
        assert!(!real_names(&unknown, &[Entry::parent(), plain.clone()]));
        assert!(!real_names(&unknown, &empty), "only \"..\": none");
        assert!(real_names(&said, &empty), "said so: empty too");
        assert!(real_names(&said, &[Entry::parent(), plain]));
    }

    #[test]
    fn a_folder_comes_with_what_its_provider_allows_there() {
        let root = vfs::test_tree::root("listing-capabilities");
        let listed = start(root, Request::default()).wait(LONG).unwrap().unwrap();
        assert!(listed.capabilities.trash);
        let plain = vfs::testing::put("changing://capabilities/", &[]);
        let listed = start(plain, Request::default())
            .wait(LONG)
            .unwrap()
            .unwrap();
        assert!(
            !listed.capabilities.trash,
            "a provider that says nothing has no bin"
        );
    }

    #[test]
    fn a_missing_folder_or_provider_is_an_error() {
        let temp = tempfile::tempdir().unwrap();
        let missing = start(
            VfsPath::local(temp.path().join("missing")),
            Request::default(),
        );
        assert_eq!(
            missing.wait(LONG).unwrap().unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        let unknown = start(VfsPath::parse("nosuch://host/"), Request::default());
        assert_eq!(
            unknown.wait(LONG).unwrap().unwrap_err().kind(),
            io::ErrorKind::Unsupported
        );
    }

    #[test]
    fn a_refresh_of_a_folder_that_is_gone_reads_the_nearest_existing_one_above() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir(temp.path().join("kept")).unwrap();
        let gone = temp.path().join("kept").join("gone").join("deeper");
        let refresh = Request {
            refresh: true,
            ..Request::default()
        };
        let listed = start(VfsPath::local(&gone), refresh)
            .wait(LONG)
            .unwrap()
            .unwrap();
        assert_eq!(listed.dir, VfsPath::local(temp.path().join("kept")));
        assert_eq!(names(&listed.entries), vec![".."]);
        let entering = start(VfsPath::local(&gone), Request::default());
        assert_eq!(
            entering.wait(LONG).unwrap().unwrap_err().kind(),
            io::ErrorKind::NotFound,
            "entering a folder that is not there is an error"
        );
    }

    #[test]
    fn the_folder_read_comes_with_its_watch() {
        let dir = vfs::testing::put("changing://listing/", &["a"]);
        let listed = start(dir, Request::default()).wait(LONG).unwrap().unwrap();
        let watch = listed.watch.unwrap();
        assert!(!watch.take_change());
        vfs::testing::put("changing://listing/", &["a", "b"]);
        assert!(watch.take_change());
        let endless = start(vfs::testing::endless(), Request::default());
        endless.stop();
        assert!(
            endless.wait(LONG).unwrap().unwrap().watch.is_none(),
            "a provider that reports no changes"
        );
    }

    #[test]
    fn a_stopped_reading_keeps_what_was_read() {
        let listing = start(vfs::testing::endless(), Request::default());
        let deadline = Instant::now() + LONG;
        while listing.read_so_far() == 0 && Instant::now() < deadline {
            thread::yield_now();
        }
        assert!(listing.wait(Duration::ZERO).is_none(), "still reading");
        listing.stop();
        let entries = listing.wait(LONG).unwrap().unwrap().entries;
        assert_eq!(
            names(&entries),
            vec!["first", "second"],
            "a provider root has no .."
        );
    }

    #[test]
    fn a_dropped_handle_stops_the_worker() {
        let listing = start(vfs::testing::endless_named("dropped"), Request::default());
        let deadline = Instant::now() + LONG;
        while listing.read_so_far() == 0 && Instant::now() < deadline {
            thread::yield_now();
        }
        drop(listing);
        while !vfs::testing::stopped("dropped") && Instant::now() < deadline {
            thread::yield_now();
        }
        assert!(vfs::testing::stopped("dropped"), "the worker ended");
    }
}
