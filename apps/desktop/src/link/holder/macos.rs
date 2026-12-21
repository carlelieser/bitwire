//! Every descriptor of every process of this user is read through
//! `libproc`; the kernel marks one that took a `flock` with `FWASLOCKED`.
//! The engine never unlocks: the mark lasts exactly as long as its lock.

#![allow(unsafe_code, reason = "libproc and kill(2) have no safe wrapper")]

use std::fs::{self, Metadata};
use std::io;
use std::mem;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::ptr;

use libc::{c_int, proc_fdinfo, vnode_info};

use super::Signal;

/// `bsd/sys/fcntl.h` in XNU, not in the SDK.
const FWASLOCKED: u32 = 0x4000;
/// `PROC_PIDFDVNODEINFO` in `sys/proc_info.h`.
const PROC_PIDFDVNODEINFO: c_int = 1;

/// `struct proc_fileinfo`.
#[repr(C)]
struct FileInfo {
    open_flags: u32,
    _status: u32,
    _offset: i64,
    _kind: i32,
    _guard_flags: u32,
}

/// `struct vnode_fdinfo`.
#[repr(C)]
struct VnodeDescriptor {
    file: FileInfo,
    vnode: vnode_info,
}

pub struct Holder {
    pid: c_int,
}

impl Holder {
    pub fn pid(&self) -> u32 {
        self.pid.unsigned_abs()
    }

    pub fn signal(&self, signal: Signal) -> io::Result<()> {
        let number = match signal {
            Signal::Terminate => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
        };
        // SAFETY: no pointers are passed.
        if unsafe { libc::kill(self.pid, number) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::ESRCH) => Ok(()),
            _ => Err(error),
        }
    }
}

pub fn find(lock: &Path, _engine: &Path) -> io::Result<Vec<Holder>> {
    let file = fs::metadata(lock)?;
    let holders = all_pids()?.into_iter().filter(|&pid| holds(pid, &file));
    Ok(holders.map(|pid| Holder { pid }).collect())
}

fn all_pids() -> io::Result<Vec<c_int>> {
    // SAFETY: a null buffer asks only for the count.
    let count = unsafe { libc::proc_listallpids(ptr::null_mut(), 0) };
    let Ok(count) = usize::try_from(count) else {
        return Err(io::Error::last_os_error());
    };
    // Room for processes started since.
    let mut pids: Vec<c_int> = vec![0; count + 64];
    let size = c_int::try_from(mem::size_of_val(pids.as_slice())).map_err(io::Error::other)?;
    // SAFETY: the buffer is `size` bytes long.
    let filled = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), size) };
    let Ok(filled) = usize::try_from(filled) else {
        return Err(io::Error::last_os_error());
    };
    pids.truncate(filled);
    Ok(pids)
}

/// A process that can't be read, such as another user's, is not counted.
fn holds(pid: c_int, file: &Metadata) -> bool {
    vnode_descriptors(pid)
        .into_iter()
        .any(|descriptor| is_locked(pid, descriptor, file))
}

fn vnode_descriptors(pid: c_int) -> Vec<c_int> {
    // SAFETY: a null buffer asks only for the size.
    let needed = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, ptr::null_mut(), 0) };
    let Ok(needed) = usize::try_from(needed) else {
        return Vec::new();
    };
    let empty = proc_fdinfo {
        proc_fd: 0,
        proc_fdtype: 0,
    };
    let mut descriptors = vec![empty; needed / mem::size_of::<proc_fdinfo>() + 16];
    let Ok(size) = c_int::try_from(mem::size_of_val(descriptors.as_slice())) else {
        return Vec::new();
    };
    // SAFETY: the buffer is `size` bytes long.
    let filled = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDLISTFDS,
            0,
            descriptors.as_mut_ptr().cast(),
            size,
        )
    };
    descriptors.truncate(usize::try_from(filled).unwrap_or(0) / mem::size_of::<proc_fdinfo>());
    let vnode = u32::try_from(libc::PROX_FDTYPE_VNODE).unwrap_or(u32::MAX);
    descriptors
        .into_iter()
        .filter(|descriptor| descriptor.proc_fdtype == vnode)
        .map(|descriptor| descriptor.proc_fd)
        .collect()
}

fn is_locked(pid: c_int, descriptor: c_int, file: &Metadata) -> bool {
    // SAFETY: plain integers; all zeros is a valid value.
    let mut info: VnodeDescriptor = unsafe { mem::zeroed() };
    let size = mem::size_of::<VnodeDescriptor>();
    let Ok(length) = c_int::try_from(size) else {
        return false;
    };
    // SAFETY: the buffer is `length` bytes long.
    let written = unsafe {
        libc::proc_pidfdinfo(
            pid,
            descriptor,
            PROC_PIDFDVNODEINFO,
            ptr::from_mut(&mut info).cast(),
            length,
        )
    };
    let stat = &info.vnode.vi_stat;
    // `st_dev` is 32 bits here; `dev()` widens it with its sign.
    let is_file = u64::from(stat.vst_dev) == file.dev() & 0xffff_ffff && stat.vst_ino == file.ino();
    written == length && is_file && info.file.open_flags & FWASLOCKED != 0
}
