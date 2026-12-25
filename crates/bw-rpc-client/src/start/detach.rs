//! Between fork and exec the engine's process starts a session of its own,
//! which also makes it lead a process group of its own, with no
//! controlling terminal: the hang-up and `Ctrl-C` of the terminal the
//! client was run from reach neither. The engine keeps the default SIGHUP
//! action, so one a person runs in a terminal still ends with it.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;

/// A failed `setsid` fails the start with its errno.
#[allow(unsafe_code, reason = "pre_exec has no safe form")]
pub(super) fn own_session(command: &mut Command) {
    let setsid = || match rustix::process::setsid() {
        Ok(_) => Ok(()),
        Err(errno) => Err(io::Error::from_raw_os_error(errno.raw_os_error())),
    };
    // SAFETY: a pre_exec closure runs between fork and exec, where only
    // async-signal-safe calls may be made; setsid is one, and the closure
    // allocates nothing.
    unsafe { command.pre_exec(setsid) };
}
