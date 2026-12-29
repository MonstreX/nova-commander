//! A job object that ends its processes with its last handle: a helper of the program's own does not
//! outlive it when it is killed. The user's commands are in none: they go on, as FAR's do.

use std::ptr::null;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};

/// The job of one process and everything it starts.
#[derive(Debug)]
pub(super) struct KillJob(HANDLE);

// SAFETY: a kernel handle may be used from any thread; one holder uses it at a time.
unsafe impl Send for KillJob {}

impl KillJob {
    /// Puts a running `process` into a new job that kills it, and what it starts from now on, when its
    /// handle closes: when this value drops or the program dies. `None` when the system does not allow
    /// it: then the process is not tied to the program.
    pub(super) fn around(process: HANDLE) -> Option<Self> {
        // SAFETY: no attributes (the handle is not inherited) and no name.
        let job = unsafe { CreateJobObjectW(null(), null()) };
        if job.is_null() {
            return None;
        }
        let job = Self(job);
        // SAFETY: both handles are live.
        (job.kill_on_close() && unsafe { AssignProcessToJobObject(job.0, process) } != 0)
            .then_some(job)
    }

    fn kill_on_close(&self) -> bool {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>()).unwrap_or(0);
        // SAFETY: the job's handle is live; `limits` is of the size given.
        unsafe {
            SetInformationJobObject(
                self.0,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size,
            ) != 0
        }
    }
}

impl Drop for KillJob {
    fn drop(&mut self) {
        // SAFETY: the handle is owned here and closed once.
        unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::AsRawHandle;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// A `cmd` that starts a program and waits for it, some 5 s: a process and what it started.
    fn tree() -> std::process::Child {
        Command::new("cmd")
            .args(["/D", "/C", "ping -n 6 127.0.0.1 >NUL"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    }

    /// Well before the tree would end by itself.
    fn ends_soon(child: &mut std::process::Child) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            if child.try_wait().unwrap().is_some() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn closing_the_job_ends_its_processes() {
        let mut killed = tree();
        let job = KillJob::around(killed.as_raw_handle()).expect("jobs inside jobs (Windows 8)");
        assert!(killed.try_wait().unwrap().is_none(), "it runs in the job");
        drop(job);
        assert!(
            ends_soon(&mut killed),
            "the job closed with its process in it"
        );
    }
}
