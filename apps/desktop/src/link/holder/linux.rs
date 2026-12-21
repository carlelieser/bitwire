//! `/proc/locks` names the process behind each `flock`; a pidfd pins it, so
//! a process id reused after the holder exits is never signalled.

use std::fs::{self, Metadata};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use rustix::io::Errno;
use rustix::process::{self, Pid, PidfdFlags};

use super::Signal;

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
    let mut holders = Vec::new();
    for pid in lockers(&file)? {
        let Some(process) = pin(pid)? else { continue };
        // Checked again once pinned: the id may have passed to another process.
        if lockers(&file)?.contains(&pid) {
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

/// The processes with a `flock` on the file that also have it open.
fn lockers(file: &Metadata) -> io::Result<Vec<u32>> {
    let table = fs::read_to_string("/proc/locks")?;
    let pids = table.lines().filter_map(|line| flock_owner(line, file.ino()));
    Ok(pids.filter(|&pid| has_open(pid, file)).collect())
}

/// `1: FLOCK  ADVISORY  WRITE 4242 08:02:131 0 EOF`; a waiter has `->`
/// where the kind is.
fn flock_owner(line: &str, inode: u64) -> Option<u32> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    let [_, kind, _, _, pid, place, ..] = fields.as_slice() else {
        return None;
    };
    let locked = place.rsplit(':').next()?.parse::<u64>().ok()?;
    let is_match = *kind == "FLOCK" && locked == inode;
    is_match.then(|| pid.parse().ok()).flatten()
}

/// Device numbers in `/proc/locks` differ from `stat` on some file systems,
/// so the device is compared through the process's own descriptors. One
/// that can't be read is not counted.
fn has_open(pid: u32, file: &Metadata) -> bool {
    let Ok(descriptors) = fs::read_dir(format!("/proc/{pid}/fd")) else {
        return false;
    };
    descriptors.flatten().any(|descriptor| {
        fs::metadata(descriptor.path()).is_ok_and(|open| open.dev() == file.dev() && open.ino() == file.ino())
    })
}
