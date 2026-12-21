//! Each process's descriptors are read through `/proc`; the `fdinfo` of one
//! that took a `flock` names the lock. A pidfd pins the process, so a process
//! id reused after the holder exits is never signalled.
//!
//! `/proc/locks` is not used: read in more than one call, it skips an entry
//! whenever a lock listed before it is released between calls. One
//! descriptor's `fdinfo` is written whole by a single call.

use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use rustix::io::Errno;
use rustix::process::{self, Pid, PidfdFlags};

use super::Signal;

const PROC: &str = "/proc";

pub struct Holder {
    pid: u32,
    process: OwnedFd,
}

impl Holder {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn signal(&self, signal: Signal) -> io::Result<()> {
        let number = match signal {
            Signal::Terminate => process::Signal::TERM,
            Signal::Kill => process::Signal::KILL,
        };
        match process::pidfd_send_signal(&self.process, number) {
            Err(Errno::SRCH) => Ok(()),
            sent => sent.map_err(io::Error::from),
        }
    }
}

pub fn find(lock: &Path, _engine: &Path) -> io::Result<Vec<Holder>> {
    let file = fs::metadata(lock)?;
    let proc = Path::new(PROC);
    let mut holders = Vec::new();
    for pid in lockers(proc, &file)? {
        let Some(process) = pin(pid)? else { continue };
        // Checked again once pinned: the id may have passed to another process.
        if holds(&proc.join(pid.to_string()), &file) {
            holders.push(Holder { pid, process });
        }
    }
    Ok(holders)
}

fn pin(pid: u32) -> io::Result<Option<OwnedFd>> {
    let Some(id) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return Ok(None);
    };
    match process::pidfd_open(id, PidfdFlags::empty()) {
        Ok(process) => Ok(Some(process)),
        Err(Errno::SRCH) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The processes listed in `proc` with a descriptor on `file` that took a
/// `flock` on it.
fn lockers(proc: &Path, file: &Metadata) -> io::Result<Vec<u32>> {
    let mut pids = Vec::new();
    for entry in fs::read_dir(proc)?.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|name| name.parse().ok()) else {
            continue;
        };
        if holds(&entry.path(), file) {
            pids.push(pid);
        }
    }
    Ok(pids)
}

/// Whether a descriptor of the process at `process` is open on `file` and
/// took a `flock` on it. A process whose descriptors can't be read, such as
/// another user's or one that ended, is not counted.
fn holds(process: &Path, file: &Metadata) -> bool {
    let Ok(descriptors) = fs::read_dir(process.join("fd")) else {
        return false;
    };
    descriptors.flatten().any(|descriptor| {
        let is_file = fs::metadata(descriptor.path())
            .is_ok_and(|open| open.dev() == file.dev() && open.ino() == file.ino());
        is_file && is_flocked(process, &descriptor.file_name())
    })
}

/// `lock:\t1: FLOCK  ADVISORY  WRITE 4242 08:02:131 0 EOF` in the
/// descriptor's `fdinfo`, which lists only locks taken through it.
fn is_flocked(process: &Path, descriptor: &OsStr) -> bool {
    let Ok(info) = fs::read_to_string(process.join("fdinfo").join(descriptor)) else {
        return false;
    };
    info.lines()
        .filter_map(|line| line.strip_prefix("lock:"))
        .any(|lock| lock.split_whitespace().nth(1) == Some("FLOCK"))
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
