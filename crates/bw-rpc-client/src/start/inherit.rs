//! What a started engine inherits from the client: its three standard
//! streams only. A detached engine outlives the client, so any other pipe
//! it held, such as the one a shell gave the client's own output, would
//! not end when the client does.

use std::io;
use std::process::Command;

/// Every descriptor above the standard three, open in this process when
/// the command is built, is closed in the engine as it execs.
#[allow(unsafe_code, reason = "pre_exec has no safe form")]
pub(super) fn standard_streams_only(command: &mut Command) -> io::Result<()> {
    use std::os::fd::BorrowedFd;
    use std::os::unix::process::CommandExt;

    use rustix::io::{Errno, FdFlags, fcntl_setfd};

    let open = open_descriptors()?;
    let close_on_exec = move || {
        for &fd in &open {
            // SAFETY: the number is only marked, never kept; one closed
            // since it was listed is refused with EBADF, which is fine.
            let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
            match fcntl_setfd(borrowed, FdFlags::CLOEXEC) {
                Ok(()) | Err(Errno::BADF) => {}
                Err(errno) => return Err(io::Error::from_raw_os_error(errno.raw_os_error())),
            }
        }
        Ok(())
    };
    // SAFETY: between fork and exec the closure only calls fcntl, which is
    // async-signal-safe, and allocates nothing.
    unsafe { command.pre_exec(close_on_exec) };
    Ok(())
}

/// The descriptors above the standard three this process has open.
fn open_descriptors() -> io::Result<Vec<std::os::fd::RawFd>> {
    use std::os::fd::RawFd;

    let listing = if cfg!(target_os = "linux") {
        "/proc/self/fd"
    } else {
        "/dev/fd"
    };
    let mut open = Vec::new();
    for entry in std::fs::read_dir(listing)? {
        let name = entry?.file_name();
        let fd = name.to_str().and_then(|name| name.parse::<RawFd>().ok());
        open.extend(fd.filter(|fd| *fd > 2));
    }
    Ok(open)
}
