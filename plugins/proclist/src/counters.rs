//! FAR's proclist performance counters (`perfthread.cpp`'s `Counters`): 23 of them, each read from the
//! system's record of a process, and what each shows per second or in percent between two reads
//! (`qwResults`): a processor time's share of the time gone by (all the processors together), a count's
//! growth per second, the others as they are.

use nc_plugin_sdk::system::ProcessRecord;
use nc_plugin_sdk::{Msg, msg};

/// How a counter is shown (FAR's `counter_type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A processor time in 100 ns units.
    Duration,
    Bytes,
    Number,
}

/// How the counter's value between two reads is had (the performance registry's types FAR reads).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rate {
    /// As it is (`PERF_COUNTER_RAWCOUNT`, `..._LARGE_RAWCOUNT`).
    Raw,
    /// Its growth's share of the time gone by, in percent (`PERF_100NSEC_TIMER`).
    Timer,
    /// Its growth per second (`PERF_COUNTER_COUNTER`, `PERF_COUNTER_BULK_COUNT`).
    PerSecond,
}

/// One counter: its name, its column's title and per second's (FAR's `idName`, `idCol`, `idCol + 1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counter {
    pub name: Msg,
    pub column: Msg,
    pub per_second_column: Msg,
    pub kind: Kind,
    pub rate: Rate,
}

const fn counter(
    name: Msg,
    column: Msg,
    per_second_column: Msg,
    kind: Kind,
    rate: Rate,
) -> Counter {
    Counter {
        name,
        column,
        per_second_column,
        kind,
        rate,
    }
}

/// The number of counters (FAR's `NCOUNTERS`).
pub const COUNT: usize = 23;

/// FAR's counters in their order (the modes name them by it: `X0` .. `X22`).
pub const COUNTERS: [Counter; COUNT] = [
    counter(
        msg!(ProcessorTime, "Processor Time"),
        msg!(CpuTime, "CPU Time"),
        msg!(Cpu, "%CPU"),
        Kind::Duration,
        Rate::Timer,
    ),
    counter(
        msg!(PrivilegedTime, "Privileged Time"),
        msg!(PrivilTime, "Privil Time"),
        msg!(Privil, "%Privil"),
        Kind::Duration,
        Rate::Timer,
    ),
    counter(
        msg!(UserTime, "User Time"),
        msg!(UserTimeColumn, "User Time"),
        msg!(Usr, "%Usr"),
        Kind::Duration,
        Rate::Timer,
    ),
    counter(
        msg!(HandleCount, "Handle Count"),
        msg!(HandlesColumn, "Handles"),
        msg!(HandlesColumn, "Handles"),
        Kind::Number,
        Rate::Raw,
    ),
    counter(
        msg!(PageFileBytes, "Page File Bytes"),
        msg!(PageFile, "Page File"),
        msg!(PageFile, "Page File"),
        Kind::Bytes,
        Rate::Raw,
    ),
    counter(
        msg!(PageFileBytesPeak, "Page File Bytes Peak"),
        msg!(PageFilePeak, "Page File Peak"),
        msg!(PageFilePeak, "Page File Peak"),
        Kind::Bytes,
        Rate::Raw,
    ),
    counter(
        msg!(WorkingSet, "Working Set"),
        msg!(MemUsage, "Mem Usage"),
        msg!(MemUsage, "Mem Usage"),
        Kind::Bytes,
        Rate::Raw,
    ),
    counter(
        msg!(WorkingSetPeak, "Working Set Peak"),
        msg!(PeakMemUsage, "Peak Mem Usage"),
        msg!(PeakMemUsage, "Peak Mem Usage"),
        Kind::Bytes,
        Rate::Raw,
    ),
    counter(
        msg!(PoolNonpagedBytes, "Pool Nonpaged Bytes"),
        msg!(NpPool, "NP Pool"),
        msg!(NpPool, "NP Pool"),
        Kind::Bytes,
        Rate::Raw,
    ),
    counter(
        msg!(PoolPagedBytes, "Pool Paged Bytes"),
        msg!(PagedPool, "Paged Pool"),
        msg!(PagedPool, "Paged Pool"),
        Kind::Bytes,
        Rate::Raw,
    ),
    counter(
        msg!(PrivateBytes, "Private Bytes"),
        msg!(PrivateBytes, "Private Bytes"),
        msg!(PrivateBytes, "Private Bytes"),
        Kind::Bytes,
        Rate::Raw,
    ),
    counter(
        msg!(PageFaults, "Page Faults"),
        msg!(PgFaults, "PgFaults"),
        msg!(PgftS, "PgFt/s"),
        Kind::Number,
        Rate::PerSecond,
    ),
    counter(
        msg!(VirtualBytes, "Virtual Bytes"),
        msg!(VmSize, "VM Size"),
        msg!(VmSize, "VM Size"),
        Kind::Bytes,
        Rate::Raw,
    ),
    counter(
        msg!(VirtualBytesPeak, "Virtual Bytes Peak"),
        msg!(VmPeak, "VM Peak"),
        msg!(VmPeak, "VM Peak"),
        Kind::Bytes,
        Rate::Raw,
    ),
    counter(
        msg!(IoDataBytes, "IO Data Bytes"),
        msg!(IoBytes, "IO Bytes"),
        msg!(BytS, "Byt/s"),
        Kind::Bytes,
        Rate::PerSecond,
    ),
    counter(
        msg!(IoReadBytes, "IO Read Bytes"),
        msg!(ReadBytes, "ReadBytes"),
        msg!(RdbS, "RdB/s"),
        Kind::Bytes,
        Rate::PerSecond,
    ),
    counter(
        msg!(IoWriteBytes, "IO Write Bytes"),
        msg!(WritBytes, "WritBytes"),
        msg!(WrbS, "WrB/s"),
        Kind::Bytes,
        Rate::PerSecond,
    ),
    counter(
        msg!(IoOtherBytes, "IO Other Bytes"),
        msg!(OthrBytes, "OthrBytes"),
        msg!(OthbS, "OthB/s"),
        Kind::Bytes,
        Rate::PerSecond,
    ),
    counter(
        msg!(IoDataOperations, "IO Data Operations"),
        msg!(IoOper, "IO Oper"),
        msg!(IoS, "IO/s"),
        Kind::Number,
        Rate::PerSecond,
    ),
    counter(
        msg!(IoReadOperations, "IO Read Operations"),
        msg!(Reads, "Reads"),
        msg!(RdS, "Rd/s"),
        Kind::Number,
        Rate::PerSecond,
    ),
    counter(
        msg!(IoWriteOperations, "IO Write Operations"),
        msg!(Writes, "Writes"),
        msg!(WrS, "Wr/s"),
        Kind::Number,
        Rate::PerSecond,
    ),
    counter(
        msg!(IoOtherOperations, "IO Other Operations"),
        msg!(OthrOps, "OthrOps"),
        msg!(OthopS, "OthOp/s"),
        Kind::Number,
        Rate::PerSecond,
    ),
    counter(
        msg!(WorkingSetPrivate, "Working Set - Private"),
        msg!(PrivMemUsage, "Priv Mem Usage"),
        msg!(PrivMemUsage, "Priv Mem Usage"),
        Kind::Bytes,
        Rate::Raw,
    ),
];

/// The working set's and the page file's counters (FAR's `IDX_WORKINGSET`, `IDX_PAGEFILE`): a process's
/// size is their sum.
pub const WORKING_SET: usize = 6;
pub const PAGE_FILE: usize = 4;

/// Whether FAR shows the counter per second when a mode asks (`can_be_per_sec`): a time or a count.
pub fn per_second(index: usize) -> bool {
    COUNTERS
        .get(index)
        .is_some_and(|counter| counter.kind != Kind::Bytes)
}

/// The counters' values in a process's record (FAR's `qwCounters`).
pub fn values(record: &ProcessRecord) -> [u64; COUNT] {
    [
        record.user_time + record.kernel_time,
        record.kernel_time,
        record.user_time,
        u64::from(record.handles),
        record.page_file,
        record.page_file_peak,
        record.working_set,
        record.working_set_peak,
        record.nonpaged_pool,
        record.paged_pool,
        record.private_bytes,
        record.page_faults,
        record.virtual_bytes,
        record.virtual_bytes_peak,
        record.read_bytes + record.write_bytes,
        record.read_bytes,
        record.write_bytes,
        record.other_bytes,
        record.read_operations + record.write_operations,
        record.read_operations,
        record.write_operations,
        record.other_operations,
        record.working_set_private,
    ]
}

/// What each counter shows between the read before (`old`) and this one, `elapsed_ms` apart, the
/// processor times shared by `processors` (FAR's `qwResults`); a counter that went down shows 0, a
/// process seen for the first time its raw counters only.
pub fn results(
    now: &[u64; COUNT],
    old: Option<&[u64; COUNT]>,
    elapsed_ms: u64,
    processors: u64,
) -> [u64; COUNT] {
    let mut shown = [0u64; COUNT];
    for (index, counter) in COUNTERS.iter().enumerate() {
        shown[index] = match (counter.rate, old) {
            (Rate::Raw, _) => now[index],
            (_, None) => 0,
            _ if elapsed_ms == 0 => 0,
            (Rate::Timer, Some(old)) => {
                now[index].saturating_sub(old[index]) / (elapsed_ms * 100) / processors.max(1)
            }
            (Rate::PerSecond, Some(old)) => {
                now[index].saturating_sub(old[index]) * 1000 / elapsed_ms
            }
        };
    }
    shown
}

#[cfg(test)]
#[path = "counters_tests.rs"]
mod tests;
