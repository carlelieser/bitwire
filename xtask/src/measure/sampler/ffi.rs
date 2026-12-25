//! The kernel calls behind [`super::read`], the one place `xtask` calls C.
#![allow(unsafe_code)]

#[cfg(target_os = "macos")]
pub(super) use macos::read;

#[cfg(target_os = "linux")]
pub(super) use linux::read;

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(super) fn read(_pid: u32) -> std::io::Result<super::Usage> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "the sampler reads macOS and Linux processes only",
    ))
}

#[cfg(target_os = "macos")]
mod macos {
    use std::io;
    use std::mem::{MaybeUninit, size_of};

    use libc::c_int;

    use super::super::{Usage, ticks};

    pub(in super::super) fn read(pid: u32) -> io::Result<Usage> {
        let pid = c_int::try_from(pid).map_err(io::Error::other)?;
        let usage = rusage(pid)?;
        let task = task_info(pid)?;
        let (numer, denom) = timebase()?;
        Ok(Usage {
            cpu: ticks(usage.ri_user_time + usage.ri_system_time, numer, denom),
            rss: task.pti_resident_size,
            written: usage.ri_diskio_byteswritten,
        })
    }

    /// CPU time, in Mach ticks, and bytes written.
    fn rusage(pid: c_int) -> io::Result<libc::rusage_info_v2> {
        let mut info = MaybeUninit::<libc::rusage_info_v2>::uninit();
        // SAFETY: `info` has room for the `rusage_info_v2` that
        // `RUSAGE_INFO_V2` asks the kernel to write, and outlives the call.
        let status = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, info.as_mut_ptr().cast()) };
        if status != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call succeeded, so the kernel wrote the whole struct.
        Ok(unsafe { info.assume_init() })
    }

    /// Resident memory, from the task's info, which a process of the same
    /// user may read without `task_for_pid`.
    fn task_info(pid: c_int) -> io::Result<libc::proc_taskinfo> {
        let mut info = MaybeUninit::<libc::proc_taskinfo>::uninit();
        let size = c_int::try_from(size_of::<libc::proc_taskinfo>()).expect("a small struct");
        // SAFETY: `info` has room for `size` bytes, the `proc_taskinfo` that
        // `PROC_PIDTASKINFO` writes, and outlives the call.
        let filled =
            unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTASKINFO, 0, info.as_mut_ptr().cast(), size) };
        if filled != size {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the kernel wrote all `size` bytes of the struct.
        Ok(unsafe { info.assume_init() })
    }

    /// Nanoseconds a Mach tick lasts, as a fraction; not 1 on Apple silicon.
    #[allow(deprecated)]
    fn timebase() -> io::Result<(u32, u32)> {
        let mut info = libc::mach_timebase_info { numer: 0, denom: 0 };
        // SAFETY: `info` is a writable `mach_timebase_info` for the call.
        let status = unsafe { libc::mach_timebase_info(&mut info) };
        if status != 0 {
            return Err(io::Error::other(format!("mach_timebase_info failed: {status}")));
        }
        Ok((info.numer, info.denom))
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io;

    use super::super::{Usage, proc_cpu_ticks, proc_resident_pages, proc_written, ticks};

    pub(in super::super) fn read(pid: u32) -> io::Result<Usage> {
        let file = |name: &str| std::fs::read_to_string(format!("/proc/{pid}/{name}"));
        let unread = |name: &str| io::Error::new(io::ErrorKind::InvalidData, format!("/proc/{pid}/{name}"));
        let cpu = proc_cpu_ticks(&file("stat")?).ok_or_else(|| unread("stat"))?;
        let pages = proc_resident_pages(&file("statm")?).ok_or_else(|| unread("statm"))?;
        let written = proc_written(&file("io")?).ok_or_else(|| unread("io"))?;
        Ok(Usage {
            cpu: ticks(cpu, 1_000_000_000, sysconf(libc::_SC_CLK_TCK)?),
            rss: pages * u64::from(sysconf(libc::_SC_PAGESIZE)?),
            written,
        })
    }

    fn sysconf(name: libc::c_int) -> io::Result<u32> {
        // SAFETY: `sysconf` reads a system value and touches no memory of ours.
        let value = unsafe { libc::sysconf(name) };
        u32::try_from(value).map_err(|_| io::Error::last_os_error())
    }
}
