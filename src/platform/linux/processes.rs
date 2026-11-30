//! far2l's task list's processes (`plist.cpp`'s `enumerateProcesses` for Linux: the behaviour, not the
//! code): every process of `/proc` with a command line (kernel threads have none), its parent, `comm`,
//! real user, processor time, age and resident memory; and its end by a signal.

use std::fs;

use crate::platform::process::{EndSignal, ProcessFacts};

/// The processes as `/proc` lists them; one gone while it is read is left out.
pub fn processes() -> std::io::Result<Vec<ProcessFacts>> {
    let clock = Clock::now();
    let mut found = Vec::new();
    for entry in fs::read_dir("/proc")?.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|name| name.parse::<u32>().ok()) else {
            continue;
        };
        if let Some(facts) = read_process(pid, &clock) {
            found.push(facts);
        }
    }
    Ok(found)
}

/// far2l's `kill`: `SIGTERM` for Del, `SIGKILL` for Shift+Del.
pub fn end_process(pid: u32, signal: EndSignal) -> std::io::Result<()> {
    let pid = pid_of(pid)?;
    let signal = match signal {
        EndSignal::Terminate => rustix::process::Signal::TERM,
        EndSignal::Kill => rustix::process::Signal::KILL,
    };
    rustix::process::kill_process(pid, signal).map_err(std::io::Error::from)
}

/// far2l's `kill(pid, 0)`: whether the process is still there.
pub fn process_alive(pid: u32) -> bool {
    pid_of(pid).is_ok_and(|pid| rustix::process::test_kill_process(pid).is_ok())
}

/// far2l's Enter in the list: the process's folder `/proc/PID`, while it is there.
pub fn process_folder(pid: u32) -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(format!("/proc/{pid}"))).filter(|folder| folder.is_dir())
}

fn pid_of(pid: u32) -> std::io::Result<rustix::process::Pid> {
    i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))
}

/// What the ages and memory are counted in: the system's uptime, its clock ticks, its page.
struct Clock {
    uptime_s: u64,
    ticks: u64,
    page_kb: u64,
}

impl Clock {
    fn now() -> Self {
        let uptime_s = fs::read_to_string("/proc/uptime")
            .ok()
            .and_then(|text| uptime_of(&text))
            .unwrap_or(0);
        Self {
            uptime_s,
            // rustix's, not `sysconf` (ADR-0029, review of the Linux implementation E12).
            ticks: rustix::param::clock_ticks_per_second(),
            page_kb: u64::try_from(rustix::param::page_size()).unwrap_or(0) / 1024,
        }
    }
}

/// `/proc/uptime`'s first number, whole seconds.
fn uptime_of(text: &str) -> Option<u64> {
    let seconds = text.split_whitespace().next()?;
    seconds.split('.').next()?.parse().ok()
}

fn read_process(pid: u32, clock: &Clock) -> Option<ProcessFacts> {
    let folder = format!("/proc/{pid}");
    let command = fs::read(format!("{folder}/cmdline")).ok()?;
    if command.is_empty() {
        return None;
    }
    let stat = fs::read_to_string(format!("{folder}/stat")).ok()?;
    let status = fs::read_to_string(format!("{folder}/status")).unwrap_or_default();
    let name = fs::read_to_string(format!("{folder}/comm")).unwrap_or_default();
    let user = real_uid(&status)
        .and_then(super::accounts::user_name)
        .unwrap_or_default();
    let mut facts = facts_of_stat(&stat, clock)?;
    facts.pid = pid;
    facts.name = name.trim_end_matches('\n').to_string();
    facts.user = user;
    Some(facts)
}

/// `/proc/PID/status`'s `Uid:` line, its first number (the real user).
fn real_uid(status: &str) -> Option<u32> {
    let line = status.lines().find_map(|line| line.strip_prefix("Uid:"))?;
    line.split_whitespace().next()?.parse().ok()
}

/// The parent, times and memory of `/proc/PID/stat`: the fields after the name in parentheses (a name
/// may hold spaces and parentheses itself, so the last `)` ends it).
fn facts_of_stat(stat: &str, clock: &Clock) -> Option<ProcessFacts> {
    let (_, after) = stat.rsplit_once(')')?;
    let fields: Vec<&str> = after.split_whitespace().collect();
    // proc(5)'s fields from the state (3) on: ppid 4, utime 14, stime 15, starttime 22, rss 24.
    let field = |number: usize| -> u64 {
        (fields.get(number - 3))
            .and_then(|text| text.parse().ok())
            .unwrap_or(0)
    };
    let mut facts = ProcessFacts {
        parent: u32::try_from(field(4)).unwrap_or(0),
        rss_kb: field(24).saturating_mul(clock.page_kb),
        ..ProcessFacts::default()
    };
    let used = field(14).saturating_add(field(15)).saturating_mul(1000);
    if let (Some(cpu_ms), Some(started)) = (
        used.checked_div(clock.ticks),
        field(22).checked_div(clock.ticks),
    ) {
        facts.cpu_ms = cpu_ms;
        facts.age_s = clock.uptime_s.saturating_sub(started);
    }
    Some(facts)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOCK: Clock = Clock {
        uptime_s: 1000,
        ticks: 100,
        page_kb: 4,
    };

    #[test]
    fn a_stat_line_gives_the_parent_times_and_memory_whatever_the_name() {
        let stat = "4242 (my (odd) name) S 17 4242 4242 0 -1 4194560 100 0 0 0 250 50 0 0 20 0 1 \
                    0 30000 1000000 512 18446744073709551615";
        let facts = facts_of_stat(stat, &CLOCK).unwrap();
        assert_eq!(facts.parent, 17);
        assert_eq!(facts.cpu_ms, 3000, "300 ticks of 100 a second");
        assert_eq!(facts.age_s, 700, "started at 300 s of 1000");
        assert_eq!(facts.rss_kb, 2048, "512 pages of 4 KiB");
        assert!(facts_of_stat("no parentheses", &CLOCK).is_none());
    }

    #[test]
    fn the_real_user_and_the_uptime_are_read() {
        let status = "Name:\tsh\nUmask:\t0022\nUid:\t1000\t0\t0\t0\nGid:\t1000\t1000\t1000\t1000\n";
        assert_eq!(real_uid(status), Some(1000));
        assert_eq!(real_uid("Name:\tsh\n"), None);
        assert_eq!(uptime_of("12345.67 54321.00\n"), Some(12345));
        assert_eq!(uptime_of(""), None);
    }

    #[test]
    fn this_process_is_listed_and_a_child_ends_by_its_signal() {
        let own = std::process::id();
        let listed = processes().unwrap();
        let me = listed.iter().find(|facts| facts.pid == own).expect("own");
        assert!(!me.name.is_empty());
        assert!(me.rss_kb > 0);
        assert!(process_alive(own));
        for signal in [EndSignal::Terminate, EndSignal::Kill] {
            let mut child = std::process::Command::new("sleep")
                .arg("30")
                .spawn()
                .unwrap();
            end_process(child.id(), signal).unwrap();
            assert!(!child.wait().unwrap().success(), "{signal:?}");
            assert!(!process_alive(child.id()), "reaped");
        }
        assert!(end_process(0, EndSignal::Kill).is_err());
    }
}
