use std::time::Duration;

mod ffi;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub cpu: Duration,
    /// Resident memory now, in bytes.
    pub rss: u64,
    pub written: u64,
}

/// The process must be this user's.
pub fn read(pid: u32) -> std::io::Result<Usage> {
    ffi::read(pid)
}

pub fn ticks(count: u64, numer: u32, denom: u32) -> Duration {
    let nanos = u128::from(count) * u128::from(numer) / u128::from(denom.max(1));
    Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
}

pub fn core_share(from: &Usage, to: &Usage, elapsed: Duration) -> f64 {
    to.cpu.saturating_sub(from.cpu).as_secs_f64() / elapsed.as_secs_f64()
}

/// Counted after the command name, which may hold spaces and parentheses.
pub fn proc_cpu_ticks(stat: &str) -> Option<u64> {
    let (_, after_name) = stat.rsplit_once(')')?;
    let mut fields = after_name.split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some(user + system)
}

pub fn proc_resident_pages(statm: &str) -> Option<u64> {
    statm.split_whitespace().nth(1)?.parse().ok()
}

/// Less `cancelled_write_bytes`, which a truncated file takes back.
pub fn proc_written(io: &str) -> Option<u64> {
    let field = |name: &str| {
        let line = io.lines().find_map(|line| line.strip_prefix(name))?;
        line.trim().parse::<u64>().ok()
    };
    let written = field("write_bytes:")?;
    Some(written.saturating_sub(field("cancelled_write_bytes:").unwrap_or(0)))
}

/// A short read is not an OS error, so it is named.
pub fn check_filled(filled: i32, wanted: i32) -> std::io::Result<()> {
    if filled == wanted {
        return Ok(());
    }
    if filled <= 0 {
        return Err(std::io::Error::last_os_error());
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("proc_pidinfo returned {filled} of the {wanted} bytes of the task info"),
    ))
}

pub fn filesystem(path: &std::path::Path) -> std::io::Result<String> {
    ffi::filesystem(path)
}

pub fn filesystem_name(magic: u64) -> String {
    let name = match magic {
        0x0102_1994 => "tmpfs",
        0x8584_58f6 => "ramfs",
        0xEF53 => "ext4",
        0x5846_5342 => "xfs",
        0x9123_683E => "btrfs",
        0x794c_7630 => "overlayfs",
        0x2fc1_2fc1 => "zfs",
        0xF2F5_2010 => "f2fs",
        0x6969 => "nfs",
        _ => return format!("0x{magic:x}"),
    };
    name.to_owned()
}
