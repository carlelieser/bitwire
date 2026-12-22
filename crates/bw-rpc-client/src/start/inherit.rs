//! What a started engine inherits from the client: its three standard
//! streams only. A detached engine outlives the client, so any other pipe
//! it held, such as the one a shell gave the client's own output, would
//! not end when the client does.
//!
//! Between fork and exec the engine's process marks every descriptor above
//! the standard three close-on-exec, calling only what is async-signal-safe
//! and allocating nothing (ARCHITECTURE §8.2). On Linux and FreeBSD one
//! `close_range` call does it; where that is refused (Linux before 5.11,
//! FreeBSD before 13.1), and on other systems, it marks the descriptors
//! listed before the fork, or, where nothing lists them, every number
//! below the descriptor limit. They are marked, not closed, as std reports
//! a failed exec through one of them.
#![allow(unsafe_code, reason = "pre_exec and close_range have no safe form")]

use std::io;
use std::os::fd::{BorrowedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::Command;

use rustix::io::{Errno, FdFlags, fcntl_setfd};
use rustix::process::{Resource, getrlimit};

/// The most descriptor numbers marked one by one when none are listed.
const MOST_MARKED: u64 = 1 << 20;

/// Which descriptors the engine's process marks when one call cannot.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Marked {
    /// Those open in this process as the command was built.
    Listed(Vec<RawFd>),
    /// Every number from 3 below this one.
    Below(RawFd),
}

pub(super) fn standard_streams_only(command: &mut Command) {
    let marked = marked(listing());
    let close_on_exec = move || {
        if is_marked_at_once() {
            return Ok(());
        }
        mark(&marked)
    };
    // SAFETY: between fork and exec the closure only calls close_range and
    // fcntl, which are async-signal-safe, and allocates nothing.
    unsafe { command.pre_exec(close_on_exec) };
}

/// The descriptors above the standard three this process lists as open:
/// none on FreeBSD, whose `/dev/fd` lists only 0 to 2 without fdescfs.
fn listing() -> io::Result<Vec<RawFd>> {
    let listing = match std::env::consts::OS {
        "linux" => "/proc/self/fd",
        "freebsd" => return Err(io::ErrorKind::Unsupported.into()),
        _ => "/dev/fd",
    };
    let mut open = Vec::new();
    for entry in std::fs::read_dir(listing)? {
        let name = entry?.file_name();
        let fd = name.to_str().and_then(|name| name.parse::<RawFd>().ok());
        open.extend(fd.filter(|fd| *fd > 2));
    }
    Ok(open)
}

/// What is listed, else every number below the descriptor limit.
fn marked(listing: io::Result<Vec<RawFd>>) -> Marked {
    match listing {
        Ok(open) => Marked::Listed(open),
        Err(_) => {
            let limit = getrlimit(Resource::Nofile).current.unwrap_or(MOST_MARKED);
            Marked::Below(RawFd::try_from(limit.min(MOST_MARKED)).unwrap_or(RawFd::MAX))
        }
    }
}

fn mark(marked: &Marked) -> io::Result<()> {
    match marked {
        Marked::Listed(open) => open.iter().try_for_each(|&fd| mark_one(fd)),
        Marked::Below(limit) => (3..*limit).try_for_each(mark_one),
    }
}

fn mark_one(fd: RawFd) -> io::Result<()> {
    // SAFETY: the number is only marked, never kept; one not open is
    // refused with EBADF, which is fine.
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    match fcntl_setfd(borrowed, FdFlags::CLOEXEC) {
        Ok(()) | Err(Errno::BADF) => Ok(()),
        Err(errno) => Err(io::Error::from_raw_os_error(errno.raw_os_error())),
    }
}

/// Whether one call marked every descriptor above 2.
#[cfg(target_os = "linux")]
fn is_marked_at_once() -> bool {
    // SAFETY: a raw system call with plain numbers; the C library's own
    // wrapper needs glibc 2.34.
    unsafe { libc::syscall(libc::SYS_close_range, 3_u32, u32::MAX, libc::CLOSE_RANGE_CLOEXEC) == 0 }
}

#[cfg(target_os = "freebsd")]
fn is_marked_at_once() -> bool {
    const CLOEXEC: libc::c_int = libc::CLOSE_RANGE_CLOEXEC as libc::c_int;
    // SAFETY: plain numbers only.
    unsafe { libc::close_range(3, u32::MAX, CLOEXEC) == 0 }
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn is_marked_at_once() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptors_that_cannot_be_listed_are_marked_up_to_the_limit() {
        let unlisted = marked(Err(io::ErrorKind::PermissionDenied.into()));

        let limit = getrlimit(Resource::Nofile).current.unwrap_or(MOST_MARKED);
        let expected = RawFd::try_from(limit.min(MOST_MARKED)).expect("a descriptor number");
        assert_eq!(unlisted, Marked::Below(expected));
        assert_eq!(marked(Ok(vec![7])), Marked::Listed(vec![7]));
    }

    #[test]
    fn every_number_below_the_bound_is_marked() {
        use std::os::fd::AsRawFd;

        let (reader, _writer) = std::io::pipe().expect("a pipe");
        fcntl_setfd(&reader, FdFlags::empty()).expect("inheritable");

        mark(&Marked::Below(reader.as_raw_fd() + 1)).expect("marked");

        let flags = rustix::io::fcntl_getfd(&reader).expect("its flags");
        assert!(flags.contains(FdFlags::CLOEXEC), "{flags:?}");
    }
}
