//! What a process has used since it started: CPU time (user and system),
//! resident memory, and bytes written to storage. Read from the kernel by
//! [`read`]: `proc_pid_rusage` and `proc_pidinfo` on macOS, `/proc` on
//! Linux; another system has no sampler.

use std::time::Duration;

mod ffi;

/// One reading of a process's totals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub cpu: Duration,
    /// Resident memory now, in bytes.
    pub rss: u64,
    pub written: u64,
}

/// The totals of the process `pid` now; it must be this user's.
pub fn read(pid: u32) -> std::io::Result<Usage> {
    ffi::read(pid)
}

/// `count` ticks of a clock whose tick is `numer / denom` nanoseconds.
pub fn ticks(count: u64, numer: u32, denom: u32) -> Duration {
    let nanos = u128::from(count) * u128::from(numer) / u128::from(denom.max(1));
    Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
}

/// The share of one core spent between two readings `elapsed` apart.
pub fn core_share(from: &Usage, to: &Usage, elapsed: Duration) -> f64 {
    to.cpu.saturating_sub(from.cpu).as_secs_f64() / elapsed.as_secs_f64()
}

/// User plus system ticks from `/proc/<pid>/stat`: its 14th and 15th
/// fields, counted after the command name, which may hold spaces and
/// parentheses.
pub fn proc_cpu_ticks(stat: &str) -> Option<u64> {
    let (_, after_name) = stat.rsplit_once(')')?;
    let mut fields = after_name.split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some(user + system)
}

/// Resident pages from `/proc/<pid>/statm`: its second field.
pub fn proc_resident_pages(statm: &str) -> Option<u64> {
    statm.split_whitespace().nth(1)?.parse().ok()
}

/// Bytes written to storage from `/proc/<pid>/io`.
pub fn proc_written(io: &str) -> Option<u64> {
    let line = io.lines().find_map(|line| line.strip_prefix("write_bytes:"))?;
    line.trim().parse().ok()
}
