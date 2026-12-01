//! A program a plugin starts kept under control (ADR-0019) on Unix: started as the leader of a process
//! group of its own, so whatever it starts is in the group too; ended with all of it on [`Job::end`]
//! (Esc), and when the job is dropped - Windows' job object as far as a process group goes (a program
//! that makes a group or a session of its own leaves it).

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

/// Every process of the group led by `leader` (a program started with `process_group(0)`) ended.
pub fn end_group(leader: u32) {
    let Ok(group) = i32::try_from(leader) else {
        return;
    };
    if group <= 1 {
        return;
    }
    // SAFETY: a signal to a process group; no memory is touched. A group already gone answers ESRCH,
    // which changes nothing.
    unsafe {
        libc::kill(-group, libc::SIGKILL);
    }
}

/// A program running in a process group of its own.
#[derive(Debug)]
pub struct Job {
    child: Child,
    /// Its group's id: the program's own (`setpgid(0, 0)` in the child).
    group: i32,
    ended: bool,
}

impl Job {
    /// `command` started as the leader of a new process group (its standard streams as set).
    pub fn start(command: &mut Command) -> io::Result<Self> {
        let child = command.process_group(0).spawn()?;
        let group = i32::try_from(child.id()).map_err(io::Error::other)?;
        Ok(Self {
            child,
            group,
            ended: false,
        })
    }

    /// How it ended, waiting at most `time`; none while it runs.
    pub fn wait_for(&mut self, time: Duration) -> io::Result<Option<ExitStatus>> {
        let until = Instant::now() + time;
        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(Some(status));
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            std::thread::sleep(left.min(Duration::from_millis(20)));
        }
    }

    /// The program ended with all it started. Its group is signalled only while it is known to be there:
    /// the program not reaped yet, or a process of the group still running - a group gone may have its
    /// number taken by another (review R1v A1, A2).
    pub fn end(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) || self.running() > 0 {
            end_group(self.group.unsigned_abs());
        }
        let _ = self.child.wait();
        self.ended = true;
    }

    /// How many of its programs still run (the processes of its group in `/proc`).
    pub fn running(&self) -> u32 {
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return 0;
        };
        let in_group = |stat: &str| {
            // `pid (name) state ppid pgrp ...`: the name may hold spaces and parentheses.
            let rest = stat.rsplit_once(')').map_or("", |(_, rest)| rest);
            let mut fields = rest.split_whitespace();
            // A zombie (`Z`) has ended; it only waits to be reaped.
            fields.next().is_some_and(|state| state != "Z")
                && fields.nth(1).and_then(|group| group.parse::<i32>().ok()) == Some(self.group)
        };
        let count = entries
            .flatten()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .bytes()
                    .all(|b| b.is_ascii_digit())
            })
            .filter_map(|entry| std::fs::read_to_string(entry.path().join("stat")).ok())
            .filter(|stat| in_group(stat))
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }
}

impl Drop for Job {
    /// What the program started still running when the job goes ends with it, the program waited for
    /// or not, as Windows' job object closes (review R1v A2: `sh -c "prog &"` left `prog` running).
    fn drop(&mut self) {
        if !self.ended {
            self.end();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_runs_to_its_end_and_one_ended_stops_with_what_it_started() {
        let mut quick = Command::new("/bin/sh");
        quick.args(["-c", "exit 3"]);
        let mut job = Job::start(&mut quick).unwrap();
        let status = job.wait_for(Duration::from_secs(10)).unwrap().unwrap();
        assert_eq!(status.code(), Some(3));
        let mut slow = Command::new("/bin/sh");
        slow.args(["-c", "sleep 30; true"]);
        let mut job = Job::start(&mut slow).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            job.running() >= 2,
            "sh and the sleep it started are in the group"
        );
        assert_eq!(
            job.wait_for(Duration::from_millis(200)).unwrap(),
            None,
            "runs"
        );
        job.end();
        let deadline = Instant::now() + Duration::from_secs(5);
        while job.running() > 0 {
            assert!(Instant::now() < deadline, "all it started ended too");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            job.wait_for(Duration::from_secs(5)).unwrap().is_some(),
            "ended"
        );
    }

    /// Review R1v A2: a program that ended and was waited for, what it started in the background still
    /// running, has that ended with the job (as Windows' job object closes).
    #[test]
    fn a_job_dropped_after_its_program_ended_ends_what_it_left() {
        let mut leaving = Command::new("/bin/sh");
        leaving.args(["-c", "sleep 30 & exit 0"]);
        let mut job = Job::start(&mut leaving).unwrap();
        assert!(job.wait_for(Duration::from_secs(10)).unwrap().is_some());
        let group = job.group;
        let left = || {
            let probe = Job {
                child: Command::new("/bin/true").spawn().unwrap(),
                group,
                ended: true,
            };
            probe.running()
        };
        assert!(left() >= 1, "the sleep runs on");
        drop(job);
        let deadline = Instant::now() + Duration::from_secs(5);
        while left() > 0 {
            assert!(Instant::now() < deadline, "ended with the job");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
